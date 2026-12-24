import { createStore, type StorageEnv } from "./storage";

const BATCH = 20;

export async function sweep(env: StorageEnv & { DB: D1Database }) {
  const store = createStore(env);
  if (!store) return;
  const { results } = await env.DB.prepare(
    `SELECT id FROM photos
     WHERE (ready = 1 OR created_at < datetime('now', '-1 hour'))
       AND NOT EXISTS (SELECT 1 FROM cards WHERE cards.photo = photos.id)
       AND NOT EXISTS (SELECT 1 FROM encounters WHERE encounters.photo = photos.id)
     ORDER BY random() LIMIT ?`,
  )
    .bind(BATCH)
    .all<{ id: string }>();
  const removed = await Promise.allSettled(results.map(({ id }) => store.remove(id).then(() => id)));
  const ids = removed.flatMap((result) => (result.status === "fulfilled" ? [result.value] : []));
  if (ids.length === 0) return;
  await env.DB.prepare("DELETE FROM photos WHERE id IN (SELECT value FROM json_each(?))").bind(JSON.stringify(ids)).run();
}
