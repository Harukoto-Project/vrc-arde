import { describe, expect, it } from "vitest";
import { compress } from "../src/photo";
import { ascii, makeJpeg, withExif } from "./jpeg";

const buffer = (bytes: Uint8Array) => new Uint8Array(bytes).buffer;

function frameOffset(jpeg: Uint8Array) {
  return jpeg.findIndex((byte, i) => byte === 0xff && [0xc0, 0xc1, 0xc2].includes(jpeg[i + 1]!));
}

function claim(jpeg: Uint8Array, width: number, height: number) {
  const patched = jpeg.slice();
  patched.set([height >> 8, height & 0xff, width >> 8, width & 0xff], frameOffset(jpeg) + 5);
  return patched;
}

describe("compress", () => {
  it("同じ大きさのWebPにして、EXIFと末尾のデータを落とす", async () => {
    const jpeg = withExif(await makeJpeg(40, 24), "SECRET-GPS");
    expect(ascii(jpeg)).toContain("SECRET-GPS");
    const webp = new Uint8Array(await compress(buffer(new Uint8Array([...jpeg, ...new TextEncoder().encode("TRAILING")]))));
    expect(ascii(webp.slice(0, 4))).toBe("RIFF");
    expect(ascii(webp.slice(8, 16))).toBe("WEBPVP8 ");
    const view = new DataView(webp.buffer);
    expect([view.getUint16(26, true) & 0x3fff, view.getUint16(28, true) & 0x3fff]).toEqual([40, 24]);
    expect(ascii(webp)).not.toContain("SECRET-GPS");
    expect(ascii(webp)).not.toContain("TRAILING");
  });

  it("JPEGでないものを拒否する", async () => {
    for (const bytes of [new Uint8Array(), new TextEncoder().encode("\x89PNG\r\n"), new Uint8Array([0xff, 0xd8, 0x00])]) {
      await expect(compress(buffer(bytes))).rejects.toMatchObject({ code: "unsupported_image" });
    }
  });

  it("途中で切れたJPEGを拒否する", async () => {
    const jpeg = await makeJpeg();
    for (const end of [3, 4, 20, frameOffset(jpeg) + 6, jpeg.length - 20, jpeg.length - 1]) {
      await expect(compress(buffer(jpeg.slice(0, end)))).rejects.toMatchObject({ code: "invalid_image" });
    }
  });

  it("SOFの寸法が0、大きすぎる、中身と違うものを拒否する", async () => {
    const jpeg = await makeJpeg();
    for (const [width, height] of [[0, 24], [40, 0], [2049, 24], [40, 65535]] as const) {
      await expect(compress(buffer(claim(jpeg, width, height)))).rejects.toMatchObject({ code: "invalid_image" });
    }
  });

  it("デコーダーが失敗しても次の画像は処理できる", async () => {
    const jpeg = await makeJpeg();
    const broken = jpeg.slice();
    broken[frameOffset(jpeg) + 11] = 0x00;
    await expect(compress(buffer(broken))).rejects.toMatchObject({ code: "invalid_image" });
    expect((await compress(buffer(jpeg))).byteLength).toBeGreaterThan(0);
  });

  it("2048pxまでは受け付ける", async () => {
    expect((await compress(buffer(await makeJpeg(2048, 8)))).byteLength).toBeGreaterThan(0);
  });
});
