import encode, { init } from "@jsquash/jpeg/encode";
import ENCODER_WASM from "@jsquash/jpeg/codec/enc/mozjpeg_enc.wasm";

export async function makeJpeg(width = 40, height = 24) {
  await init(ENCODER_WASM);
  const data = new Uint8ClampedArray(width * height * 4).map((_, i) => (i % 4 === 3 ? 255 : (i * 7) % 256));
  return new Uint8Array(await encode({ data, width, height, colorSpace: "srgb" } as unknown as Parameters<typeof encode>[0]));
}

export function withExif(jpeg: Uint8Array, text: string) {
  const payload = new TextEncoder().encode(`Exif\0\0${text}`);
  const length = payload.length + 2;
  return new Uint8Array([0xff, 0xd8, 0xff, 0xe1, length >> 8, length & 0xff, ...payload, ...jpeg.slice(2)]);
}

export function ascii(bytes: ArrayBuffer | Uint8Array) {
  return new TextDecoder("latin1").decode(bytes);
}
