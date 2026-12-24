import decode, { init as initDecoder } from "@jsquash/jpeg/decode";
import DECODER_WASM from "@jsquash/jpeg/codec/dec/mozjpeg_dec.wasm";
import encode, { init as initEncoder } from "@jsquash/webp/encode";
import ENCODER_WASM from "@jsquash/webp/codec/enc/webp_enc_simd.wasm";

const MAX_SIDE = 2048;

export class ImageError extends Error {
  constructor(readonly code: "unsupported_image" | "invalid_image") {
    super(code);
  }
}

export async function compress(jpeg: ArrayBuffer): Promise<ArrayBuffer> {
  const size = jpegSize(new Uint8Array(jpeg));
  await initDecoder(DECODER_WASM);
  const image = await decode(jpeg).catch(() => null);
  if (!image || image.width !== size.width || image.height !== size.height) throw new ImageError("invalid_image");
  await initEncoder(ENCODER_WASM);
  return encode(image, { quality: 80 });
}

function jpegSize(bytes: Uint8Array) {
  if (bytes[0] !== 0xff || bytes[1] !== 0xd8 || bytes[2] !== 0xff) throw new ImageError("unsupported_image");

  const byte = (at: number) => {
    const value = bytes[at];
    if (value === undefined) throw new ImageError("invalid_image");
    return value;
  };
  const word = (at: number) => (byte(at) << 8) | byte(at + 1);
  const require = (condition: boolean) => {
    if (!condition) throw new ImageError("invalid_image");
  };

  let size: { width: number; height: number } | null = null;
  let scanned = false;
  let at = 2;
  for (;;) {
    require(byte(at) === 0xff);
    while (byte(at) === 0xff) at++;
    const marker = byte(at++);
    if (marker === 0xd9) break;
    require(marker >= 0xc0 && (marker < 0xd0 || marker > 0xd8));
    const length = word(at);
    require(length >= 2 && at + length <= bytes.length);

    if (marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc) {
      require(!size && length >= 8 && byte(at + 2) === 8 && length === 8 + 3 * byte(at + 7));
      size = { height: word(at + 3), width: word(at + 5) };
      require([size.width, size.height].every((side) => side > 0 && side <= MAX_SIDE));
    }
    at += length;

    if (marker === 0xda) {
      require(size !== null);
      scanned = true;
      while (byte(at) !== 0xff || byte(at + 1) === 0 || (byte(at + 1) & 0xf8) === 0xd0) at++;
    }
  }
  if (!size || !scanned) throw new ImageError("invalid_image");
  return size;
}
