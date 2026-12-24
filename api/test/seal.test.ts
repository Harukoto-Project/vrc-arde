import { describe, expect, it } from "vitest";
import { importKey, open, seal } from "../src/seal";

const base64 = (length: number, fill: number) => btoa(String.fromCharCode(...new Uint8Array(length).fill(fill)));
const plain = new TextEncoder().encode("写真の中身").buffer as ArrayBuffer;
const id = "a".repeat(32);

describe("seal", () => {
  it("封をして開けると元に戻り、ノンスは毎回違う", async () => {
    const key = await importKey(base64(32, 1));
    const [first, second] = [await seal(key, id, plain), await seal(key, id, plain)];
    expect(new TextDecoder().decode(first.slice(0, 4))).toBe("ARDP");
    expect(first[4]).toBe(1);
    expect(first.length).toBe(5 + 12 + plain.byteLength + 16);
    expect(first.slice(5, 17)).not.toEqual(second.slice(5, 17));
    expect(await open(key, id, first)).toEqual(plain);
  });

  it("どのバイトが変わっても、短くても、鍵やIDが違っても開けない", async () => {
    const key = await importKey(base64(32, 1));
    const sealed = await seal(key, id, plain);
    for (let i = 0; i < sealed.length; i++) {
      const tampered = sealed.slice();
      tampered[i]! ^= 1;
      await expect(open(key, id, tampered)).rejects.toThrow();
    }
    for (const length of [0, 4, 17, sealed.length - 1]) await expect(open(key, id, sealed.slice(0, length))).rejects.toThrow();
    await expect(open(await importKey(base64(32, 2)), id, sealed)).rejects.toThrow();
    await expect(open(key, "b".repeat(32), sealed)).rejects.toThrow();
  });

  it("32バイトのbase64以外の鍵を拒否する", async () => {
    for (const value of [undefined, "", base64(31, 1), base64(33, 1), base64(16, 1), `${base64(32, 1)}\n`, "!".repeat(44)]) {
      await expect(importKey(value)).rejects.toThrow();
    }
  });
});
