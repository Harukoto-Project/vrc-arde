import { describe, expect, it, vi } from "vitest";
import { createStore, MAX_OBJECT_BYTES, type StorageEnv } from "../src/storage";

const id = "0123456789abcdef".repeat(2);
const config: StorageEnv = { SEAWEEDFS_ENDPOINT: "https://s3.example.test", SEAWEEDFS_BUCKET: "arde" };

function fake(response: () => Response = () => new Response(null)) {
  return vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) => response());
}

const sent = (send: ReturnType<typeof fake>) => send.mock.calls[0]![0] as Request;

describe("storage", () => {
  it("鍵がなければ署名せずにパス形式で送る", async () => {
    const send = fake();
    await createStore(config, send)!.put(id, new Uint8Array([1]));
    expect(sent(send).url).toBe(`https://s3.example.test/arde/photos/${id}`);
    expect(sent(send).method).toBe("PUT");
    expect(sent(send).redirect).toBe("manual");
    expect(sent(send).headers.has("authorization")).toBe(false);
    expect(send.mock.calls[0]![1]!.signal).toBeInstanceOf(AbortSignal);
  });

  it("鍵があればSigV4で署名する", async () => {
    const send = fake();
    const env = { ...config, SEAWEEDFS_ACCESS_KEY: "access", SEAWEEDFS_SECRET_KEY: "secret", SEAWEEDFS_PREFIX: "a/b", SEAWEEDFS_REGION: "ap-1" };
    await createStore(env, send)!.remove(id);
    expect(sent(send).url).toBe(`https://s3.example.test/arde/a/b/${id}`);
    expect(sent(send).redirect).toBe("manual");
    expect(sent(send).headers.get("authorization")).toMatch(/^AWS4-HMAC-SHA256 Credential=access\/\d{8}\/ap-1\/s3\/aws4_request/);
  });

  it("httpはlocalhostと127.0.0.1だけ許す", () => {
    for (const SEAWEEDFS_ENDPOINT of ["http://localhost:8333", "http://127.0.0.1:8333/"]) {
      expect(createStore({ ...config, SEAWEEDFS_ENDPOINT })).not.toBeNull();
    }
  });

  it("不正な設定では使わない", () => {
    const invalid: StorageEnv[] = [
      {},
      { SEAWEEDFS_ENDPOINT: "not a url" },
      { SEAWEEDFS_ENDPOINT: "http://s3.example.test" },
      { SEAWEEDFS_ENDPOINT: "http://localhost.example.test" },
      { SEAWEEDFS_ENDPOINT: "ftp://localhost" },
      { SEAWEEDFS_ENDPOINT: "https://user:pass@s3.example.test" },
      { SEAWEEDFS_ENDPOINT: "https://s3.example.test?" },
      { SEAWEEDFS_ENDPOINT: "https://s3.example.test#x" },
      { SEAWEEDFS_BUCKET: "" },
      { SEAWEEDFS_BUCKET: ".." },
      { SEAWEEDFS_BUCKET: "a/b" },
      { SEAWEEDFS_PREFIX: ".." },
      { SEAWEEDFS_PREFIX: "a/./b" },
      { SEAWEEDFS_PREFIX: "a//b" },
      { SEAWEEDFS_PREFIX: "%2e%2e" },
      { SEAWEEDFS_ACCESS_KEY: "access" },
      { SEAWEEDFS_SECRET_KEY: "secret" },
    ];
    for (const override of invalid) {
      expect(createStore(Object.keys(override).length ? { ...config, ...override } : override), JSON.stringify(override)).toBeNull();
    }
  });

  it("サーバーが作った形のID以外は送らない", async () => {
    const send = fake();
    for (const bad of ["../x", "A".repeat(32), `${id}0`, ""]) await expect(createStore(config, send)!.get(bad)).rejects.toThrow();
    expect(send).not.toHaveBeenCalled();
  });

  it("404は取得ではなし、削除では成功、書き込みでは失敗", async () => {
    const store = createStore(config, fake(() => new Response("missing", { status: 404 })))!;
    expect(await store.get(id)).toBeNull();
    await expect(store.remove(id)).resolves.toBeUndefined();
    await expect(store.put(id, new Uint8Array([1]))).rejects.toThrow();
  });

  it("リダイレクトや失敗は固定の文と状態だけを記録する", async () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    for (const status of [301, 307, 403, 500]) {
      const send = fake(() => new Response("upstream secret", { status, headers: { location: "https://elsewhere.test" } }));
      await expect(createStore(config, send)!.get(id)).rejects.toThrow("photo storage request failed");
      expect(send).toHaveBeenCalledTimes(1);
      expect(log).toHaveBeenLastCalledWith("photo storage request failed", status);
    }
    const broken = createStore(config, () => Promise.reject(new Error("https://s3.example.test down")))!;
    await expect(broken.get(id)).rejects.toThrow(/^photo storage request failed$/);
    expect(log).toHaveBeenLastCalledWith("photo storage request failed", 0);
    log.mockRestore();
  });

  it("content-lengthがなくても大きすぎる応答を打ち切る", async () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    const chunk = new Uint8Array(1024 * 1024);
    let sentBytes = 0;
    const endless = () =>
      new Response(new ReadableStream({ pull: (controller) => ((sentBytes += chunk.length), controller.enqueue(chunk.slice())) }));
    await expect(createStore(config, fake(endless))!.get(id)).rejects.toThrow();
    expect(sentBytes).toBeLessThan(MAX_OBJECT_BYTES * 2);
    log.mockRestore();
  });
});
