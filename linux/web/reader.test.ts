import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ImageData } from "../../src/wealth/glyphs";
import type { PlacedSlot } from "../../src/wealth/reader";
import type { Reading } from "../../src/wealth/tall-digits";
import shapes from "./digits-1440.json";

const upstream = vi.hoisted(() => ({ rows: [] as unknown[], second: [] as unknown[] }));
vi.mock("../../src/wealth/reader", () => ({ readCurrency: () => upstream.rows }));
vi.mock("../../src/wealth/tall-digits", () => ({ readTallCounts: (_: unknown, cells: unknown[]) => cells.map((c) => upstream.second[upstream.rows.indexOf(c)]) }));
const { exactDigits, readCurrency } = await import("./reader");

const SIZE = 92;
/** Cells side by side, dark or `art` bright, with these counts drawn as the game does. */
function tab(counts: string[], art = 20, height = 1440): ImageData {
  const width = SIZE * counts.length, data = new Uint8Array(width * SIZE * 4).fill(art);
  counts.forEach((count, cell) => {
    let x = cell * SIZE + 16;
    for (const digit of count) {
      const { top, rows } = shapes[digit as keyof typeof shapes];
      rows.forEach((row, dy) => [...row].forEach((c, dx) => {
        if (c !== " ") data.fill(c === "#" ? 252 : 10, ((top + dy) * width + x + dx) * 4, ((top + dy) * width + x + dx) * 4 + 3);
      }));
      x += Math.max(...rows.map((r) => r.length)) - 1;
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
  it("reads every count up to 999, and longer ones", () => {
    for (let n = 1; n < 1000; n++) expect(exactDigits(tab([String(n)]), 0, 0)).toBe(String(n));
    for (const n of ["2020", "5000", "98765"]) expect(exactDigits(tab([n]), 0, 0)).toBe(n);
  });
  it("reads them over bright art, but not the art, nor a digit partly covered", () => {
    expect(exactDigits(tab(["36"], 230), 0, 0)).toBe("36");
    expect(exactDigits(tab([""], 230), 0, 0)).toBe("");
    const covered = tab(["8"]);
    covered.data.fill(120, covered.width * 4 * 22, covered.width * 4 * 25);
    expect(exactDigits(covered, 0, 0)).toBe("");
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
