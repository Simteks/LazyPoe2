import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ImageData } from "../../src/wealth/glyphs";
import type { PlacedSlot } from "../../src/wealth/reader";
import type { Reading } from "../../src/wealth/tall-digits";
import shapes from "./digits-1440.json";

const upstream = vi.hoisted(() => ({ rows: [] as unknown[], second: [] as unknown[] }));
vi.mock("../../src/wealth/reader", () => ({ readCurrency: () => upstream.rows }));
vi.mock("../../src/wealth/tall-digits", () => ({ readTallCounts: (_: unknown, cells: unknown[]) => cells.map((c) => upstream.second[upstream.rows.indexOf(c)]) }));
const { drawnCount, drawnDigits, readCurrency } = await import("./reader");

const SIZE = 92;
/** Cells side by side, dark or `art` bright, with these counts drawn as the game does: each time with another sample of the digit. */
function tab(counts: string[], art = 20, height = 1440): ImageData {
  const width = SIZE * counts.length, data = new Uint8Array(width * SIZE * 4).fill(art);
  let turn = 0;
  counts.forEach((count, cell) => {
    let x = cell * SIZE + 16;
    for (const digit of count) {
      const all = shapes[digit as keyof typeof shapes], { top, width: w, data: drawn } = all[turn++ % all.length]!;
      [...atob(drawn)].forEach((c, i) => {
        const at = ((top + Math.floor(i / w)) * width + x + (i % w)) * 4;
        if (c.charCodeAt(0) !== 255) data.fill(c.charCodeAt(0), at, at + 3);
      });
      x += w - 1;
    }
  });
  return { width, height: SIZE, data, game: { width: 3440, height } };
}
/** The faint picture of an empty cell. */
function picture(image: ImageData, cell: number): ImageData {
  for (let y = 14; y < 60; y += 2) image.data.fill(70, (y * image.width + cell * SIZE + 20) * 4, (y * image.width + cell * SIZE + 50) * 4);
  return image;
}
const row = (i: number, count: PlacedSlot["count"] = { kind: "unknown" }, frameScore = 0.9): PlacedSlot =>
  ({ slot: String(i), name: "x", count, frameScore, x: i * SIZE, y: 0, size: SIZE });
const known = (value: number) => ({ kind: "exact" as const, value });
const values = (image: ImageData) => readCurrency(image).map((r) => (r.count.kind === "exact" ? r.count.value : "?"));

describe("the digits as the game draws them", () => {
  it("reads every count up to 99, and longer ones", () => {
    for (let n = 1; n < 1000; n += n < 99 ? 1 : 13) expect(drawnDigits(tab([String(n)]), 0, 0).text).toBe(String(n));
    for (const n of ["2020", "5000", "98765"]) expect(drawnDigits(tab([n]), 0, 0).text).toBe(n);
  });
  it("reads them over bright art, but not the art, nor a digit half covered", () => {
    expect(drawnDigits(tab(["36"], 230), 0, 0).text).toBe("36");
    expect(drawnDigits(tab([""], 230), 0, 0).text).toBe("");
    const covered = tab(["8"]);
    covered.data.fill(120, covered.width * 4 * 22, covered.width * 4 * 32);
    expect(drawnDigits(covered, 0, 0).text).toBe("");
  });
});

describe("a count in bright art", () => {
  const lost = { text: "1", sure: false, more: true };
  it("is read alone when upstream's reader lost its way, unless a doubt is left", () => {
    expect(drawnCount(tab(["40"]), 0, 0, lost)).toBe(40);
    expect(drawnCount(tab(["40"]), 0, 0, { ...lost, more: false })).toBeNull();
    expect(drawnCount(tab(["40"]), 0, 0, { ...lost, text: "4.6K" })).toBeNull();
    expect(drawnCount(tab(["41"]), 0, 0, { ...lost, text: "4" })).toBeNull();
  });
  it("isn't read when something like a K comes after", () => {
    const image = tab(["40"]);
    for (let y = 18; y < 31; y++) image.data.fill(250, (y * image.width + 50) * 4, (y * image.width + 52) * 4);
    expect(drawnCount(image, 0, 0, lost)).toBeNull();
    expect(drawnCount(image, 0, 0, { text: "40", sure: false })).toBeNull();
  });
});

describe("what upstream left unread", () => {
  beforeEach(() => { upstream.rows = []; upstream.second = []; });
  const set = (rows: PlacedSlot[], second: (Reading | null)[]) => { upstream.rows = rows; upstream.second = second; };
  const seen = (text: string, more = false): Reading => ({ text, sure: false, more });

  it("is read when both readers see the same digits", () => {
    set([row(0), row(1), row(2), row(3)], [seen("102"), seen("35"), seen("21.6K"), seen("2", true)]);
    expect(values(tab(["102", "36", "21", "2"]))).toEqual([102, "?", "?", 2]);
    // More than one digit and something after them: it could be "21.6K".
    set([row(0)], [seen("21", true)]);
    expect(values(tab(["21"]))).toEqual(["?"]);
  });
  it("is zero without a count, once the tab's others are read", () => {
    set([row(0, known(5)), row(1, known(6)), row(2, known(7)), row(3), row(4, { kind: "unknown" }, 0.7)], [null, null, null, seen(""), seen("")]);
    expect(values(picture(picture(tab(["5", "6", "7", "", ""]), 3), 4))).toEqual([5, 6, 7, 0, "?"]);
    // Evenly dark: something may be over it.
    expect(values(tab(["5", "6", "7", "", ""]))).toEqual([5, 6, 7, "?", "?"]);
    set([row(0, known(0)), row(1, known(6)), row(2)], [null, null, seen("")]);
    expect(values(picture(tab(["", "6", ""]), 2))).toEqual([0, 6, "?"]);
  });
  it("stays as it is at another height, and what was read is never changed", () => {
    set([row(0), row(1, known(9))], [seen("4"), null]);
    expect(values(tab(["4", "8"], 20, 2160))).toEqual(["?", 9]);
    expect(values(tab(["4", "8"]))).toEqual([4, 9]);
  });
});
