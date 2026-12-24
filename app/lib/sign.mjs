// API呼び出しの署名(api/src/index.ts の確認と同じ組み立て方)。開発用の鍵は api/.dev.vars の APP_KEY と合わせる。
import { createHash, createHmac } from "node:crypto";

const sha256 = (data) => createHash("sha256").update(data).digest("hex");

export function signedHeaders(key, method, path, body = "") {
  const time = Math.floor(Date.now() / 1000);
  const message = [method, path, time, sha256(key), sha256(body)].join("\n");
  return {
    authorization: `Bearer ${key}`,
    "x-arde-time": String(time),
    "x-arde-signature": createHmac("sha256", process.env.ARDE_APP_KEY ?? "dev-app-key").update(message).digest("hex"),
  };
}
