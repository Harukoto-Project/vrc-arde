const HEADER = [0x41, 0x52, 0x44, 0x50, 1];
const NONCE_END = HEADER.length + 12;

export async function importKey(base64 = ""): Promise<CryptoKey> {
  if (!/^[A-Za-z0-9+/]{43}=$/.test(base64)) throw new Error("invalid photo key");
  const raw = Uint8Array.from(atob(base64), (char) => char.charCodeAt(0));
  return crypto.subtle.importKey("raw", raw, "AES-GCM", false, ["encrypt", "decrypt"]);
}

export async function seal(key: CryptoKey, id: string, plain: ArrayBuffer): Promise<Uint8Array> {
  const nonce = crypto.getRandomValues(new Uint8Array(12));
  const sealed = await crypto.subtle.encrypt(gcm(nonce, id), key, plain);
  const envelope = new Uint8Array(NONCE_END + sealed.byteLength);
  envelope.set(HEADER);
  envelope.set(nonce, HEADER.length);
  envelope.set(new Uint8Array(sealed), NONCE_END);
  return envelope;
}

export async function open(key: CryptoKey, id: string, envelope: Uint8Array): Promise<ArrayBuffer> {
  if (!HEADER.every((byte, i) => envelope[i] === byte)) throw new Error("invalid envelope");
  return crypto.subtle.decrypt(gcm(envelope.slice(HEADER.length, NONCE_END), id), key, envelope.slice(NONCE_END));
}

function gcm(nonce: Uint8Array, id: string) {
  const additionalData = new Uint8Array([...HEADER, ...new TextEncoder().encode(id)]);
  return { name: "AES-GCM", iv: nonce, additionalData, tagLength: 128 };
}
