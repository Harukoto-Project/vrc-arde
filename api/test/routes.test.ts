import { applyD1Migrations, createExecutionContext, waitOnExecutionContext } from "cloudflare:test";
import { env } from "cloudflare:workers";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import worker from "../src/index";
import { ascii, makeJpeg, withExif } from "./jpeg";

const objects = new Map<string, Uint8Array>();
let failing: string | null = null;
let users = 0;

const allow = { limit: async () => ({ success: true }) };
const testEnv = {
  ...env,
  LIMITER: allow,
  PHOTO_LIMITER: allow,
  APP_KEY: "test-app-key",
  INVITE_CODE: "",
  REGISTRATIONS_PER_DAY: "1000",
  PHOTO_ENCRYPTION_KEY: btoa("k".repeat(32)),
  SEAWEEDFS_ENDPOINT: "http://127.0.0.1:8333",
  SEAWEEDFS_BUCKET: "arde",
  SEAWEEDFS_PREFIX: "photos",
  SEAWEEDFS_REGION: "",
  SEAWEEDFS_ACCESS_KEY: "",
  SEAWEEDFS_SECRET_KEY: "",
};

beforeAll(() => applyD1Migrations(env.DB, (env as unknown as { TEST_MIGRATIONS: Parameters<typeof applyD1Migrations>[1] }).TEST_MIGRATIONS));

beforeEach(() => {
  vi.spyOn(globalThis, "fetch").mockImplementation(async (input, init) => {
    const request = new Request(input, init);
    if (request.method === failing) return new Response(null, { status: 500 });
    if (request.method === "PUT") objects.set(request.url, new Uint8Array(await request.arrayBuffer()));
    if (request.method === "DELETE") objects.delete(request.url);
    const stored = objects.get(request.url);
    if (request.method !== "GET") return new Response(null);
    return stored ? new Response(stored.slice()) : new Response(null, { status: 404 });
  });
  vi.spyOn(console, "error").mockImplementation(() => {});
});

afterEach(() => {
  vi.restoreAllMocks();
  failing = null;
});

const hex = (buffer: ArrayBuffer) => Array.from(new Uint8Array(buffer), (byte) => byte.toString(16).padStart(2, "0")).join("");
const encode = (text: string) => new TextEncoder().encode(text);

async function call(key: string, method: string, path: string, body?: string | Uint8Array, overrides: object = {}, type = "image/jpeg") {
  const bytes = typeof body === "string" ? encode(body) : (body ?? new Uint8Array());
  const time = String(Math.floor(Date.now() / 1000));
  const keyHash = hex(await crypto.subtle.digest("SHA-256", encode(key)));
  const message = [method, path, time, keyHash, hex(await crypto.subtle.digest("SHA-256", bytes))].join("\n");
  const appKey = await crypto.subtle.importKey("raw", encode(testEnv.APP_KEY), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const request = new Request(`https://arde.test${path}`, {
    method,
    body: body === undefined ? undefined : bytes,
    headers: {
      authorization: `Bearer ${key}`,
      "x-arde-time": time,
      "x-arde-signature": hex(await crypto.subtle.sign("HMAC", appKey, encode(message))),
      "content-type": typeof body === "string" ? "application/json" : type,
    },
  });
  const ctx = createExecutionContext();
  const response = await worker.fetch(request, { ...testEnv, ...overrides }, ctx);
  await waitOnExecutionContext(ctx);
  return response;
}

async function newUser(name = "user") {
  const id = `${name}${++users}`;
  const key = users.toString(16).padStart(64, "0");
  expect((await call(key, "PUT", "/v1/card", JSON.stringify({ id, name }))).status).toBe(200);
  return key;
}

async function upload(key: string) {
  const response = await call(key, "PUT", "/v1/card/photo", withExif(await makeJpeg(), "SECRET-GPS"));
  expect(response.status).toBe(200);
  return (await response.json<{ photo: string }>()).photo;
}

async function meet(a: string, b: string) {
  const room = hex(crypto.getRandomValues(new Uint8Array(32)).buffer);
  const join = (key: string) => call(key, "POST", "/v1/exchange", JSON.stringify({ room }));
  const responses = await Promise.all([join(a), join(b)]);
  return Promise.all(responses.map(async (response) => (await response.json<{ partner: { photo: string | null } }>()).partner));
}

async function encounters(key: string) {
  const response = await call(key, "GET", "/v1/encounters");
  return (await response.json<{ encounters: { id: number; card: Record<string, unknown> }[] }>()).encounters;
}

const stored = (id: string) => objects.get(`http://127.0.0.1:8333/arde/photos/${id}`);
const row = (id: string) => env.DB.prepare("SELECT ready FROM photos WHERE id = ?").bind(id).first<{ ready: number }>();

describe("写真", () => {
  it("アップロードすると暗号化して保存し、本人はWebPを読める", async () => {
    const key = await newUser();
    const id = await upload(key);
    expect(id).toMatch(/^[0-9a-f]{32}$/);
    expect(await row(id)).toEqual({ ready: 1 });
    expect(await (await call(key, "GET", "/v1/card")).json()).toMatchObject({ photo: id });

    const response = await call(key, "GET", "/v1/card/photo");
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("image/webp");
    expect(response.headers.get("x-content-type-options")).toBe("nosniff");
    expect(response.headers.get("cache-control")).toBe("no-store");
    const webp = new Uint8Array(await response.arrayBuffer());
    expect(ascii(webp.slice(8, 12))).toBe("WEBP");

    const atRest = ascii(stored(id)!);
    expect(atRest.startsWith("ARDP")).toBe(true);
    expect(atRest).not.toContain("WEBP");
    expect(atRest).not.toContain("SECRET-GPS");
    expect(atRest).not.toContain(ascii(webp.slice(20, 52)));
  });

  it("PUT /v1/card は写真を変えない", async () => {
    const key = await newUser();
    const id = await upload(key);
    await call(key, "PUT", "/v1/card", JSON.stringify({ id: `renamed${users}`, name: "n", photo: null }));
    expect(await (await call(key, "GET", "/v1/card")).json()).toMatchObject({ photo: id });
  });

  it("交換した相手は交換時点の写真を読め、他人は読めない", async () => {
    const [alice, bob, stranger] = [await newUser("alice"), await newUser("bob"), await newUser("eve")];
    const first = await upload(alice);
    const [fromBob, fromAlice] = await meet(alice, bob);
    expect(fromBob).toMatchObject({ photo: null });
    expect(fromAlice).toMatchObject({ photo: first, palette: "aurora" });

    const [encounter] = await encounters(bob);
    expect(encounter!.card).toMatchObject({ photo: first, side: "left" });
    const path = `/v1/encounters/${encounter!.id}/photo`;
    expect((await call(bob, "GET", path)).status).toBe(200);
    expect((await call(stranger, "GET", path)).status).toBe(404);
    expect((await call(alice, "GET", path)).status).toBe(404);
    expect((await call(stranger, "GET", "/v1/card/photo")).status).toBe(404);

    const second = await upload(alice);
    await call(alice, "DELETE", "/v1/card/photo");
    expect(stored(second)).toBeUndefined();
    expect(stored(first)).toBeDefined();
    expect((await call(bob, "GET", path)).status).toBe(200);

    expect((await call(bob, "DELETE", `/v1/encounters/${encounter!.id}`)).status).toBe(204);
    expect(stored(first)).toBeUndefined();
    expect(await row(first)).toBeNull();
  });

  it("差し替え、削除、名刺の削除、ブロックで使わなくなった写真を消す", async () => {
    const [alice, bob] = [await newUser(), await newUser()];
    const first = await upload(alice);
    const second = await upload(alice);
    expect(stored(first)).toBeUndefined();
    expect(await row(first)).toBeNull();

    expect((await call(alice, "DELETE", "/v1/card/photo")).status).toBe(204);
    expect(stored(second)).toBeUndefined();
    expect((await call(alice, "GET", "/v1/card/photo")).status).toBe(404);

    const third = await upload(alice);
    await meet(alice, bob);
    await call(alice, "DELETE", "/v1/card/photo");
    await call(bob, "POST", `/v1/encounters/${(await encounters(bob))[0]!.id}/block`);
    expect(stored(third)).toBeUndefined();

    const fourth = await upload(alice);
    expect((await call(alice, "DELETE", "/v1/card")).status).toBe(204);
    expect(stored(fourth)).toBeUndefined();
  });

  it("削除に失敗した行は残して次に消し、書き込み中の行は1時間待つ", async () => {
    const key = await newUser();
    const id = await upload(key);
    failing = "DELETE";
    await call(key, "DELETE", "/v1/card/photo");
    expect(await row(id)).toEqual({ ready: 1 });
    failing = "PUT";
    expect((await call(key, "PUT", "/v1/card/photo", await makeJpeg())).status).toBe(503);
    failing = null;
    const pending = await env.DB.prepare("SELECT id FROM photos WHERE ready = 0").first<{ id: string }>();

    const run = async () => {
      const ctx = createExecutionContext();
      await worker.scheduled({} as ScheduledController, testEnv, ctx);
      await waitOnExecutionContext(ctx);
    };
    await run();
    expect(await row(id)).toBeNull();
    expect(stored(id)).toBeUndefined();
    expect(await row(pending!.id)).toEqual({ ready: 0 });
    await env.DB.prepare("UPDATE photos SET created_at = datetime('now', '-2 hours') WHERE id = ?").bind(pending!.id).run();
    await run();
    expect(await row(pending!.id)).toBeNull();
  });

  it("受け付けられないアップロードを理由ごとに返す", async () => {
    const key = await newUser();
    const jpeg = await makeJpeg();
    const expectError = async (response: Response, status: number, error: string) => {
      expect(response.status).toBe(status);
      expect(await response.json()).toEqual({ error });
    };
    await expectError(await call("f".repeat(64), "PUT", "/v1/card/photo", jpeg), 404, "no_card");
    await expectError(await call(key, "PUT", "/v1/card/photo", jpeg, {}, "image/png"), 415, "unsupported_image");
    await expectError(await call(key, "PUT", "/v1/card/photo", encode("GIF89a")), 415, "unsupported_image");
    await expectError(await call(key, "PUT", "/v1/card/photo", jpeg.slice(0, 100)), 422, "invalid_image");
    await expectError(await call(key, "PUT", "/v1/card/photo", new Uint8Array(3 * 1024 * 1024 + 1)), 413, "too_large");
    const limited = { PHOTO_LIMITER: { limit: async () => ({ success: false }) } };
    await expectError(await call(key, "PUT", "/v1/card/photo", jpeg, limited), 429, "rate_limited");
  });

  it("写真以外の本文は16KiBまで", async () => {
    const key = await newUser();
    const body = JSON.stringify({ id: "big", name: "n", extra: "a".repeat(17 * 1024) });
    expect((await call(key, "PUT", "/v1/card", body)).status).toBe(413);
    expect((await call(key, "POST", "/v1/card/photo", new Uint8Array(17 * 1024))).status).toBe(413);
  });

  it("保存先や鍵が未設定なら写真だけ503になる", async () => {
    const key = await newUser();
    for (const unset of [{ SEAWEEDFS_ENDPOINT: "" }, { PHOTO_ENCRYPTION_KEY: "" }]) {
      for (const [method, path, body] of [["PUT", "/v1/card/photo", await makeJpeg()], ["GET", "/v1/card/photo"], ["GET", "/v1/encounters/1/photo"]] as const) {
        const response = await call(key, method, path, body, unset);
        expect(response.status).toBe(503);
        expect(await response.json()).toEqual({ error: "photo_unavailable" });
      }
      expect((await call(key, "GET", "/v1/card", undefined, unset)).status).toBe(200);
      expect((await call(key, "DELETE", "/v1/card/photo", undefined, unset)).status).toBe(204);
    }
  });
});
