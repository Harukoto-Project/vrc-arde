import { Hono } from "hono";
import { bodyLimit } from "hono/body-limit";
import type { Outcome, Profile } from "./room";

export { Room } from "./room";

type App = {
  // APP_KEY はアプリの署名鍵(ビルド時の ARDE_APP_KEY と同じ値)。
  // INVITE_CODE を設定すると、新しい名刺の登録に招待コードが必要になる
  Bindings: Env & { APP_KEY?: string; INVITE_CODE?: string; REGISTRATIONS_PER_DAY?: string };
  Variables: { keyHash: string };
};

type Card = Omit<Profile, "id" | "vrcName">;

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

app.use("/v1/*", bodyLimit({ maxSize: 16 * 1024, onError: (c) => c.json({ error: "too_large" }, 413) }));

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
  const card = await ownCard(c.env.DB, c.get("keyHash"));
  return card ? c.json(card) : c.json({ error: "no_card" }, 404);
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
  return c.body(null, 204);
});

// 同じインスタンスの相手が現れるまで待って、相手の名刺を返す
app.post("/v1/exchange", async (c) => {
  const body = await c.req.json<unknown>().catch(() => null);
  const room = roomOf(body);
  const vrcName = (body as { vrcName?: unknown } | null)?.vrcName ?? "";
  if (!room || !isText(vrcName, 64)) return c.json({ error: "invalid_request" }, 400);

  const keyHash = c.get("keyHash");
  const card = await ownCard(c.env.DB, keyHash);
  if (!card) return c.json({ error: "no_card" }, 404);

  const { results } = await c.env.DB.prepare(
    "SELECT blocked AS other FROM blocks WHERE owner = ?1 UNION SELECT owner FROM blocks WHERE blocked = ?1",
  )
    .bind(keyHash)
    .all<{ other: string }>();

  const outcome: Outcome = await c.env.ROOMS.getByName(room).join({
    keyHash,
    profile: { ...card, vrcName },
    blocked: results.map((row) => row.other),
  });
  if ("error" in outcome) return c.json(outcome, ERROR_STATUS[outcome.error]);

  const { partner } = outcome;
  await c.env.DB.prepare("INSERT INTO encounters (owner, partner, data) VALUES (?, ?, ?)")
    .bind(keyHash, partner.keyHash, JSON.stringify(partner.profile))
    .run();
  return c.json({ partner: partner.profile });
});

app.delete("/v1/exchange", async (c) => {
  const room = roomOf(await c.req.json<unknown>().catch(() => null));
  if (!room) return c.json({ error: "invalid_request" }, 400);
  await c.env.ROOMS.getByName(room).leave(c.get("keyHash"));
  return c.body(null, 204);
});

app.get("/v1/encounters", async (c) => {
  const { results } = await c.env.DB.prepare(
    "SELECT id, data, created_at FROM encounters WHERE owner = ? ORDER BY id DESC LIMIT 500",
  )
    .bind(c.get("keyHash"))
    .all<{ id: number; data: string; created_at: string }>();
  return c.json({
    encounters: results.map((row) => ({ id: row.id, at: row.created_at, card: JSON.parse(row.data) as Profile })),
  });
});

app.delete("/v1/encounters/:id", async (c) => {
  await c.env.DB.prepare("DELETE FROM encounters WHERE id = ? AND owner = ?")
    .bind(Number(c.req.param("id")), c.get("keyHash"))
    .run();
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
  const row = await db.prepare("SELECT id, data FROM cards WHERE key_hash = ?").bind(keyHash).first<{ id: string; data: string }>();
  return row && { id: row.id, ...(JSON.parse(row.data) as Card) };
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

function isText(value: unknown, max: number): value is string {
  return typeof value === "string" && value.length <= max && !/\p{Cc}/u.test(value);
}

function parseCard(body: unknown) {
  if (typeof body !== "object" || body === null) return null;
  const { id, name, message = "", links = [] } = body as Record<string, unknown>;
  if (typeof id !== "string" || !/^[a-z0-9_-]{3,32}$/.test(id)) return null;
  if (!isText(name, 64) || name.trim() === "" || !isText(message, 200)) return null;
  if (!Array.isArray(links) || links.length > 5) return null;
  if (!links.every((link): link is string => isText(link, 200) && link.startsWith("https://"))) return null;
  return { id, card: { name, message, links } satisfies Card };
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

export default app;
