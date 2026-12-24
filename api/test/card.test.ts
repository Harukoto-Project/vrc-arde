import { describe, expect, it } from "vitest";
import { parseCard, readCard } from "../src/card";

const base = { id: "alice", name: "アリス" };
const defaults = {
  message: "", links: [], vrchat: "", x: "", environment: "", voice: "", language: "", friend: "", avatar: "",
  likes: "", dislikes: "", weekday: null, holiday: null, palette: "aurora", mode: "light", side: "left",
};

describe("parseCard", () => {
  it("省いた項目は既定値になり、知らないキーと photo は捨てる", () => {
    expect(parseCard({ ...base, photo: "x", extra: 1 })).toEqual({ id: "alice", card: { name: "アリス", ...defaults } });
  });

  it("上限ちょうどの値を受け付ける", () => {
    const input = {
      vrchat: "a".repeat(64), avatar: "a".repeat(64), likes: "a".repeat(120), dislikes: "a".repeat(120),
      weekday: { start: 0, end: 23, extra: 1 }, holiday: null, palette: "midnight", mode: "dark", side: "right",
    };
    expect(parseCard({ ...base, ...input })?.card).toMatchObject({ ...input, weekday: { start: 0, end: 23 } });
  });

  it("上限を超えた値や型の違う値を拒否する", () => {
    const invalid = [
      ...["vrchat", "x", "environment", "voice", "language", "friend", "avatar"].map((key) => ({ [key]: "a".repeat(65) })),
      { likes: "a".repeat(121) }, { dislikes: "a".repeat(121) }, { x: null }, { voice: 1 }, { friend: "a\nb" },
      { weekday: { start: -1, end: 1 } }, { weekday: { start: 0, end: 24 } }, { holiday: { start: 1.5, end: 2 } },
      { holiday: { start: 1 } }, { holiday: "1-2" }, { palette: "red" }, { mode: null }, { side: "top" },
    ];
    for (const input of invalid) expect(parseCard({ ...base, ...input }), JSON.stringify(input)).toBeNull();
  });

  it("配色の名前はアプリと同じ", () => {
    for (const palette of ["sakura", "aurora", "midnight"]) {
      expect(parseCard({ ...base, palette })?.card.palette).toBe(palette);
      expect(readCard(JSON.stringify({ palette })).palette).toBe(palette);
    }
  });

  it("古い配色の名前は新しい名前に読み替える", () => {
    for (const [old, palette] of [["cyan", "aurora"], ["mint", "aurora"], ["coral", "sakura"], ["lilac", "midnight"]]) {
      expect(parseCard({ ...base, palette: old })?.card.palette).toBe(palette);
      expect(readCard(JSON.stringify({ palette: old })).palette).toBe(palette);
    }
  });

  it("知らない配色は受け付けず、保存済みなら既定値で読む", () => {
    for (const palette of ["red", "toString", "", 1, null]) {
      expect(parseCard({ ...base, palette }), String(palette)).toBeNull();
      expect(readCard(JSON.stringify({ palette })).palette).toBe("aurora");
    }
  });

  it("古い名刺は読むときに既定値を補う", () => {
    expect(readCard(JSON.stringify({ name: "古い", message: "", links: [] }))).toEqual({ ...defaults, name: "古い" });
  });
});
