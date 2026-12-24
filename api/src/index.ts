import { Hono, type Context } from "hono";
import { bodyLimit } from "hono/body-limit";
import { isText, parseCard, readCard } from "./card";
import { compress, ImageError } from "./photo";
import type { Outcome, Profile } from "./room";
import { importKey, open, seal } from "./seal";
import { createStore, type StorageEnv } from "./storage";
import { sweep } from "./sweep";

export { Room } from "./room";

type App = {
  // APP_KEY はアプリの署名鍵(ビルド時の ARDE_APP_KEY と同じ値)。
  // INVITE_CODE を設定すると、新しい名刺の登録に招待コードが必要になる
  Bindings: Env & StorageEnv & { APP_KEY?: string; INVITE_CODE?: string; REGISTRATIONS_PER_DAY?: string; PHOTO_ENCRYPTION_KEY?: string };
  Variables: { keyHash: string };
};

const ERROR_STATUS = { no_partner: 408, busy: 409, cancelled: 409 } as const;

/** アプリの時計のずれと、署名の使い回しを許す秒数 */
const SIGNATURE_WINDOW = 300;

const app = new Hono<App>();

app.use("/v1/*", async (c, next) => {
  const { success } = await c.env.LIMITER.limit({ key: network(c.req.header("cf-connecting-ip")) });
  if (!success) return c.json({ error: "rate_limited" }, 429);

  // 鍵はアプリが生成する。サーバーにはハッシュだけを残す
  const key = c.req.header("authorization")?.match(/^Bearer ([0-9a-f]{64})$/)?.[1];
  if (!key) return c.json({ error: "unauthorized" }, 401);
  const keyHash = hex(await sha256(key));
  c.set("keyHash", keyHash);
  c.header("Cache-Control", "no-store");
  await next();
});

const limitBody = (maxSize: number) => bodyLimit({ maxSize, onError: (c) => c.json({ error: "too_large" }, 413) });
const smallBody = limitBody(16 * 1024);
const photoBody = limitBody(3 * 1024 * 1024);

app.use("/v1/*", async (c, next) => {
  if (c.req.method !== "PUT" || c.req.path !== "/v1/card/photo") return smallBody(c, next);
  const { success } = await c.env.PHOTO_LIMITER.limit({ key: network(c.req.header("cf-connecting-ip")) });
  if (!success) return c.json({ error: "rate_limited" }, 429);
  return photoBody(c, next);
});

// 公式アプリが署名した呼び出しだけを受け付ける(app/src/api.rs の sign と同じ組み立て方)
app.use("/v1/*", async (c, next) => {
  if (!c.env.APP_KEY) return c.json({ error: "server_misconfigured" }, 500);

  const time = c.req.header("x-arde-time") ?? "";
  const signature = c.req.header("x-arde-signature") ?? "";
  if (!/^\d{1,12}$/.test(time) || !/^[0-9a-f]{64}$/.test(signature)) return c.json({ error: "bad_signature" }, 401);
  if (Math.abs(Date.now() / 1000 - Number(time)) > SIGNATURE_WINDOW) return c.json({ error: "clock_skew" }, 401);

  const body = await c.req.arrayBuffer();
  const message = [c.req.method, new URL(c.req.url).pathname, time, c.get("keyHash"), hex(await crypto.subtle.digest("SHA-256", body))];
  const appKey = await crypto.subtle.importKey("raw", new TextEncoder().encode(c.env.APP_KEY), { name: "HMAC", hash: "SHA-256" }, false, ["verify"]);
  const valid = await crypto.subtle.verify("HMAC", appKey, Uint8Array.from(signature.match(/../g)!, (byte) => parseInt(byte, 16)), new TextEncoder().encode(message.join("\n")));
  if (!valid) return c.json({ error: "bad_signature" }, 401);
  await next();
});

app.get("/v1/card", async (c) => {
  const own = await ownCard(c.env.DB, c.get("keyHash"));
  return own ? c.json({ ...own.card, photo: own.photo }) : c.json({ error: "no_card" }, 404);
});

app.put("/v1/card", async (c) => {
  const body = await c.req.json<unknown>().catch(() => null);
  const input = parseCard(body);
  if (!input) return c.json({ error: "invalid_card" }, 400);

  const keyHash = c.get("keyHash");
  const exists = await c.env.DB.prepare("SELECT 1 FROM cards WHERE key_hash = ?").bind(keyHash).first();
  if (!exists && c.env.INVITE_CODE && !(await sameText(c.req.header("x-invite-code") ?? "", c.env.INVITE_CODE))) {
    return c.json({ error: "invite_required" }, 403);
  }

  // 署名鍵がアプリから抜き出されても大量登録できないように、回線ごとに1日の新規登録数を抑える
  const source = exists ? null : hex(await sha256(network(c.req.header("cf-connecting-ip"))));
  if (source) {
    const limit = Number(c.env.REGISTRATIONS_PER_DAY ?? 5);
    await c.env.DB.prepare("DELETE FROM registrations WHERE day < date('now')").run();
    const reserved = await c.env.DB.prepare(
      `INSERT INTO registrations (source, day, count) VALUES (?1, date('now'), 1)
       ON CONFLICT (source, day) DO UPDATE SET count = count + 1 WHERE count < ?2
       RETURNING count`,
    )
      .bind(source, limit)
      .first();
    if (!reserved) return c.json({ error: "registration_limit" }, 429);
  }

  try {
    await c.env.DB.prepare(
      `INSERT INTO cards (key_hash, id, data) VALUES (?, ?, ?)
       ON CONFLICT (key_hash) DO UPDATE SET id = excluded.id, data = excluded.data, updated_at = datetime('now')`,
    )
      .bind(keyHash, input.id, JSON.stringify(input.card))
      .run();
  } catch (error) {
    if (String(error).includes("UNIQUE constraint failed: cards.id")) {
      // IDの重複は登録数に数えない
      if (source) {
        await c.env.DB.prepare("UPDATE registrations SET count = count - 1 WHERE source = ? AND day = date('now')").bind(source).run();
      }
      return c.json({ error: "id_taken" }, 409);
    }
    throw error;
  }
  return c.json({ id: input.id });
});

// 自分の名刺を消すと、相手が受け取った分もすべて消える
app.delete("/v1/card", async (c) => {
  const keyHash = c.get("keyHash");
  const db = c.env.DB;
  await db.batch([
    db.prepare("DELETE FROM cards WHERE key_hash = ?").bind(keyHash),
    db.prepare("DELETE FROM encounters WHERE owner = ?1 OR partner = ?1").bind(keyHash),
    db.prepare("DELETE FROM blocks WHERE owner = ?1 OR blocked = ?1").bind(keyHash),
  ]);
  c.executionCtx.waitUntil(sweep(c.env));
  return c.body(null, 204);
});

app.put("/v1/card/photo", async (c) => {
  if (c.req.header("content-type") !== "image/jpeg") return c.json({ error: "unsupported_image" }, 415);
  const keyHash = c.get("keyHash");
  const db = c.env.DB;
  if (!(await ownCard(db, keyHash))) return c.json({ error: "no_card" }, 404);
  const storage = await photoStorage(c.env);
  if (!storage) return c.json({ error: "photo_unavailable" }, 503);

  let webp: ArrayBuffer;
  try {
    webp = await compress(await c.req.arrayBuffer());
  } catch (error) {
    if (!(error instanceof ImageError)) throw error;
    return c.json({ error: error.code }, error.code === "unsupported_image" ? 415 : 422);
  }

  const id = hex(crypto.getRandomValues(new Uint8Array(16)).buffer);
  await db.prepare("INSERT INTO photos (id, owner) VALUES (?, ?)").bind(id, keyHash).run();
  try {
    await storage.store.put(id, await seal(storage.key, id, webp));
  } catch {
    return c.json({ error: "photo_unavailable" }, 503);
  }
  const [updated] = await db.batch([
    db.prepare("UPDATE cards SET photo = ? WHERE key_hash = ?").bind(id, keyHash),
    db.prepare("UPDATE photos SET ready = 1 WHERE id = ?").bind(id),
  ]);
  c.executionCtx.waitUntil(sweep(c.env));
  return updated?.meta.changes ? c.json({ photo: id }) : c.json({ error: "no_card" }, 404);
});

app.delete("/v1/card/photo", async (c) => {
  await c.env.DB.prepare("UPDATE cards SET photo = NULL WHERE key_hash = ?").bind(c.get("keyHash")).run();
  c.executionCtx.waitUntil(sweep(c.env));
  return c.body(null, 204);
});

app.get("/v1/card/photo", (c) =>
  sendPhoto(c, c.env.DB.prepare("SELECT photo FROM cards WHERE key_hash = ?").bind(c.get("keyHash"))),
);

app.get("/v1/encounters/:id/photo", (c) =>
  sendPhoto(c, c.env.DB.prepare("SELECT photo FROM encounters WHERE id = ? AND owner = ?").bind(Number(c.req.param("id")), c.get("keyHash"))),
);

// 同じインスタンスの相手が現れるまで待って、相手の名刺を返す
app.post("/v1/exchange", async (c) => {
  const body = await c.req.json<unknown>().catch(() => null);
  const room = roomOf(body);
  const vrcName = (body as { vrcName?: unknown } | null)?.vrcName ?? "";
  if (!room || !isText(vrcName, 64)) return c.json({ error: "invalid_request" }, 400);

  const keyHash = c.get("keyHash");
  const own = await ownCard(c.env.DB, keyHash);
  if (!own) return c.json({ error: "no_card" }, 404);

  const { results } = await c.env.DB.prepare(
    "SELECT blocked AS other FROM blocks WHERE owner = ?1 UNION SELECT owner FROM blocks WHERE blocked = ?1",
  )
    .bind(keyHash)
    .all<{ other: string }>();

  const outcome: Outcome = await c.env.ROOMS.getByName(room).join({
    keyHash,
    profile: { ...own.card, vrcName },
    blocked: results.map((row) => row.other),
  });
  if ("error" in outcome) return c.json(outcome, ERROR_STATUS[outcome.error]);

  const { partner } = outcome;
  const row = await c.env.DB.prepare(
    `INSERT INTO encounters (owner, partner, data, photo) VALUES (?1, ?2, ?3, (SELECT photo FROM cards WHERE key_hash = ?2))
     RETURNING photo`,
  )
    .bind(keyHash, partner.keyHash, JSON.stringify(partner.profile))
    .first<{ photo: string | null }>();
  return c.json({ partner: { ...partner.profile, photo: row?.photo ?? null } });
});

app.delete("/v1/exchange", async (c) => {
  const room = roomOf(await c.req.json<unknown>().catch(() => null));
  if (!room) return c.json({ error: "invalid_request" }, 400);
  await c.env.ROOMS.getByName(room).leave(c.get("keyHash"));
  return c.body(null, 204);
});

app.get("/v1/encounters", async (c) => {
  const { results } = await c.env.DB.prepare(
    "SELECT id, data, photo, created_at FROM encounters WHERE owner = ? ORDER BY id DESC LIMIT 500",
  )
    .bind(c.get("keyHash"))
    .all<{ id: number; data: string; photo: string | null; created_at: string }>();
  return c.json({
    encounters: results.map((row) => ({ id: row.id, at: row.created_at, card: { ...readCard(row.data), photo: row.photo } })),
  });
});

app.delete("/v1/encounters/:id", async (c) => {
  await c.env.DB.prepare("DELETE FROM encounters WHERE id = ? AND owner = ?")
    .bind(Number(c.req.param("id")), c.get("keyHash"))
    .run();
  c.executionCtx.waitUntil(sweep(c.env));
  return c.body(null, 204);
});

// ブロックすると二度と組にならず、お互いの受け取った名刺も消える
app.post("/v1/encounters/:id/block", async (c) => {
  const keyHash = c.get("keyHash");
  const db = c.env.DB;
  const row = await db
    .prepare("SELECT partner, data FROM encounters WHERE id = ? AND owner = ?")
    .bind(Number(c.req.param("id")), keyHash)
    .first<{ partner: string; data: string }>();
  if (!row) return c.json({ error: "not_found" }, 404);

  await db.batch([
    db
      .prepare("INSERT OR IGNORE INTO blocks (owner, blocked, name) VALUES (?, ?, ?)")
      .bind(keyHash, row.partner, (JSON.parse(row.data) as Profile).name),
    db
      .prepare("DELETE FROM encounters WHERE (owner = ?1 AND partner = ?2) OR (owner = ?2 AND partner = ?1)")
      .bind(keyHash, row.partner),
  ]);
  c.executionCtx.waitUntil(sweep(c.env));
  return c.body(null, 204);
});

app.get("/v1/blocks", async (c) => {
  const { results } = await c.env.DB.prepare("SELECT id, name FROM blocks WHERE owner = ? ORDER BY id DESC")
    .bind(c.get("keyHash"))
    .all<{ id: number; name: string }>();
  return c.json({ blocks: results });
});

app.delete("/v1/blocks/:id", async (c) => {
  await c.env.DB.prepare("DELETE FROM blocks WHERE id = ? AND owner = ?")
    .bind(Number(c.req.param("id")), c.get("keyHash"))
    .run();
  return c.body(null, 204);
});

async function ownCard(db: D1Database, keyHash: string) {
  const row = await db
    .prepare("SELECT id, data, photo FROM cards WHERE key_hash = ?")
    .bind(keyHash)
    .first<{ id: string; data: string; photo: string | null }>();
  return row && { card: { id: row.id, ...readCard(row.data) }, photo: row.photo };
}

async function photoStorage(env: App["Bindings"]) {
  const store = createStore(env);
  const key = await importKey(env.PHOTO_ENCRYPTION_KEY).catch(() => null);
  return store && key ? { store, key } : null;
}

async function sendPhoto(c: Context<App>, query: D1PreparedStatement) {
  const storage = await photoStorage(c.env);
  if (!storage) return c.json({ error: "photo_unavailable" }, 503);
  const id = (await query.first<{ photo: string | null }>())?.photo;
  if (!id) return c.json({ error: "not_found" }, 404);
  try {
    const sealed = await storage.store.get(id);
    if (!sealed) return c.json({ error: "not_found" }, 404);
    const webp = await open(storage.key, id, sealed).catch(() => console.error("photo decryption failed"));
    if (!webp) return c.json({ error: "photo_unavailable" }, 503);
    return c.body(webp, 200, { "Content-Type": "image/webp", "X-Content-Type-Options": "nosniff" });
  } catch {
    return c.json({ error: "photo_unavailable" }, 503);
  }
}

/** room はインスタンスIDのSHA-256。サーバーはどのワールドかを知らない。 */
function roomOf(body: unknown) {
  const room = (body as { room?: unknown } | null)?.room;
  return typeof room === "string" && /^[0-9a-f]{64}$/.test(room) ? room : null;
}

/** 回数を数える単位。IPv6は1回線に大量のアドレスが割り当てられるので、/64 にまとめる */
function network(ip = "local") {
  if (!ip.includes(":")) return ip;
  const [head = "", tail = ""] = ip.split("::");
  const groups = head ? head.split(":") : [];
  if (ip.includes("::")) {
    const rest = tail ? tail.split(":") : [];
    groups.push(...Array<string>(Math.max(0, 8 - groups.length - rest.length)).fill("0"), ...rest);
  }
  return groups.slice(0, 4).join(":");
}

function sha256(text: string) {
  return crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
}

function hex(buffer: ArrayBuffer) {
  return Array.from(new Uint8Array(buffer), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

async function sameText(a: string, b: string) {
  return crypto.subtle.timingSafeEqual(await sha256(a), await sha256(b));
}

export default {
  fetch: app.fetch,
  scheduled: (_, env, ctx) => ctx.waitUntil(sweep(env)),
} satisfies ExportedHandler<App["Bindings"]>;
