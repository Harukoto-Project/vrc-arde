import { AwsClient } from "aws4fetch";

const TIMEOUT_MS = 10_000;
export const MAX_OBJECT_BYTES = 8 * 1024 * 1024;

export type StorageEnv = {
  SEAWEEDFS_ENDPOINT?: string;
  SEAWEEDFS_BUCKET?: string;
  SEAWEEDFS_PREFIX?: string;
  SEAWEEDFS_REGION?: string;
  SEAWEEDFS_ACCESS_KEY?: string;
  SEAWEEDFS_SECRET_KEY?: string;
};

export type Store = NonNullable<ReturnType<typeof createStore>>;

export function createStore(env: StorageEnv, send: typeof fetch = fetch) {
  const base = baseUrl(env);
  const { SEAWEEDFS_ACCESS_KEY: accessKeyId, SEAWEEDFS_SECRET_KEY: secretAccessKey } = env;
  if (!base || !accessKeyId !== !secretAccessKey) return null;
  const region = env.SEAWEEDFS_REGION || "us-east-1";
  const signer = accessKeyId && secretAccessKey ? new AwsClient({ accessKeyId, secretAccessKey, region, service: "s3" }) : null;

  async function request<T>(method: string, id: string, read: (response: Response) => Promise<T>, body?: Uint8Array) {
    if (!/^[0-9a-f]{32}$/.test(id)) throw new Error("invalid photo id");
    let status = 0;
    try {
      const url = `${base}/${id}`;
      const init: RequestInit = { method, body, redirect: "manual" };
      const signed = signer ? await signer.sign(url, init) : new Request(url, init);
      const response = await send(signed, { signal: AbortSignal.timeout(TIMEOUT_MS) });
      status = response.status;
      if (response.ok) return await read(response);
      await response.body?.cancel();
      if (status === 404 && method !== "PUT") return null;
    } catch {}
    console.error("photo storage request failed", status);
    throw new Error("photo storage request failed");
  }

  const discard = async (response: Response) => void (await response.body?.cancel());
  return {
    put: async (id: string, bytes: Uint8Array) => void (await request("PUT", id, discard, bytes)),
    get: (id: string) => request("GET", id, readCapped),
    remove: async (id: string) => void (await request("DELETE", id, discard)),
  };
}

function baseUrl({ SEAWEEDFS_ENDPOINT: endpoint, SEAWEEDFS_BUCKET: bucket = "", SEAWEEDFS_PREFIX: prefix }: StorageEnv) {
  if (!endpoint || !URL.canParse(endpoint) || /[?#]/.test(endpoint)) return null;
  const url = new URL(endpoint);
  const local = url.hostname === "localhost" || url.hostname === "127.0.0.1";
  if (url.protocol !== "https:" && !(url.protocol === "http:" && local)) return null;
  if (url.username || url.password) return null;
  if (!/^[a-z0-9][a-z0-9.-]{1,61}[a-z0-9]$/.test(bucket) || bucket.includes("..")) return null;
  const segments = (prefix || "photos").split("/");
  if (!segments.every((segment) => /^[A-Za-z0-9_-]+$/.test(segment))) return null;
  return [url.href.replace(/\/+$/, ""), bucket, ...segments].join("/");
}

async function readCapped(response: Response) {
  const chunks: Uint8Array[] = [];
  let size = 0;
  for await (const chunk of response.body ?? []) {
    size += chunk.byteLength;
    if (size > MAX_OBJECT_BYTES) throw new Error("photo too large");
    chunks.push(chunk);
  }
  return new Uint8Array(await new Blob(chunks).arrayBuffer());
}
