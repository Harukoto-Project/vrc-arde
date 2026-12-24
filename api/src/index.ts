import { Hono } from "hono";
import type { Outcome, Profile } from "./room";

export { Room } from "./room";

type App = {
  // INVITE_CODE を設定すると、新しい名刺の登録に招待コードが必要になる
  Bindings: Env & { INVITE_CODE?: string };
  Variables: { keyHash: string };
};

type Card = Omit<Profile, "id" | "vrcName">;

const ERROR_STATUS = { no_partner: 408, busy: 409, cancelled: 409 } as const;

const app = new Hono<App>();

app.use("/v1/*", async (c, next) => {
  const { success } = await c.env.LIMITER.limit({ key: c.req.header("cf-connecting-ip") ?? "local" });
  if (!success) return c.json({ error: "rate_limited" }, 429);

  // 鍵はアプリが生成する。サーバーにはハッシュだけを残す
  const key = c.req.header("authorization")?.match(/^Bearer ([0-9a-f]{64})$/)?.[1];
  if (!key) return c.json({ error: "unauthorized" }, 401);
  c.set("keyHash", hex(await sha256(key)));
  await next();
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

  try {
    await c.env.DB.prepare(
      `INSERT INTO cards (key_hash, id, data) VALUES (?, ?, ?)
       ON CONFLICT (key_hash) DO UPDATE SET id = excluded.id, data = excluded.data, updated_at = datetime('now')`,
    )
      .bind(keyHash, input.id, JSON.stringify(input.card))
      .run();
  } catch (error) {
    if (String(error).includes("UNIQUE constraint failed: cards.id")) return c.json({ error: "id_taken" }, 409);
    throw error;
  }
  return c.json({ id: input.id });
});

// 同じインスタンスの相手が現れるまで待って、相手の名刺を返す
app.post("/v1/exchange", async (c) => {
  const body = await c.req.json<unknown>().catch(() => null);
  const room = roomOf(body);
  const vrcName = (body as { vrcName?: unknown } | null)?.vrcName ?? "";
  if (!room || !isText(vrcName, 64)) return c.json({ error: "invalid_request" }, 400);

  const profile = await ownProfile(c.env.DB, c.get("keyHash"));
  if (!profile) return c.json({ error: "no_card" }, 404);

  const outcome: Outcome = await c.env.ROOMS.getByName(room).join({ ...profile, vrcName });
  c.header("Cache-Control", "no-store");
  if ("error" in outcome) return c.json(outcome, ERROR_STATUS[outcome.error]);
  return c.json(outcome);
});

app.delete("/v1/exchange", async (c) => {
  const room = roomOf(await c.req.json<unknown>().catch(() => null));
  if (!room) return c.json({ error: "invalid_request" }, 400);

  const profile = await ownProfile(c.env.DB, c.get("keyHash"));
  if (profile) await c.env.ROOMS.getByName(room).leave(profile.id);
  return c.body(null, 204);
});

async function ownProfile(db: D1Database, keyHash: string) {
  const row = await db.prepare("SELECT id, data FROM cards WHERE key_hash = ?").bind(keyHash).first<{ id: string; data: string }>();
  return row && { id: row.id, ...(JSON.parse(row.data) as Card) };
}

/** room はインスタンスIDのSHA-256。サーバーはどのワールドかを知らない。 */
function roomOf(body: unknown) {
  const room = (body as { room?: unknown } | null)?.room;
  return typeof room === "string" && /^[0-9a-f]{64}$/.test(room) ? room : null;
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
