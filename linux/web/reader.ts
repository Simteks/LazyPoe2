// The Currency tab's reader: upstream's (src/wealth/reader.ts), then a closer look at what it left
// unread in a 1440 px high game. Upstream compares the digits with ones resized from other window
// heights, and doubts many; the empty cells with pictures of them, which it doesn't have for all.
//
// But the game draws a digit with the very same pixels each time, white with a black outline, over
// the item's art: `digits-1440.json` has them ("#" stroke, "." outline) at the default text size.
// At another size or height nothing here fits, and upstream's answer stays.
import type { Count } from "../../src/wealth/count";
import type { ImageData } from "../../src/wealth/glyphs";
import { readCurrency as upstream, type PlacedSlot } from "../../src/wealth/reader";
import { readTallCounts } from "../../src/wealth/tall-digits";
import shapes from "./digits-1440.json";

// Everything else as upstream has it, for the reader of the other tabs: `readCurrency` below goes before theirs.
export * from "../../src/wealth/reader";

const HEIGHT = 1440;
/** A stroke is at least this white, an outline at most this bright (of 255). */
const STROKE = 190;
const OUTLINE = 100;
/** Where the first digit can start in its cell, and how far the next one can be from the last. */
const FIRST = [14, 21] as const;
const GAP = [-1, 5] as const;
/** The cell found can be this far from its place, in height. */
const SLACK = 2;
/** The part of a cell counts are drawn in, and how white it is at most without one: the pictures of
 * the empty cells reach 80, a count 248. */
const COUNT_AREA = { x: 12, y: 12, w: 48, h: 26 };
const NO_COUNT = 120;
/** The faint picture of an empty cell varies at least this much there (45 to 80): an even dark area may
 * be something over the cell. */
const PICTURE = 30;
/** Counts read in the same image before a cell without one is taken for empty: the screen isn't dimmed. */
const ENOUGH = 3;

interface Digit { digit: string; top: number; width: number; strokes: [number, number][]; outline: [number, number][] }

const digits: Digit[] = Object.entries(shapes).map(([digit, { top, rows }]) => {
  const at = (mark: string) => rows.flatMap((row, y) => [...row].flatMap((c, x): [number, number][] => (c === mark ? [[x, y]] : [])));
  return { digit, top, width: Math.max(...rows.map((r) => r.length)), strokes: at("#"), outline: at(".") };
});

function fits(image: ImageData, { strokes, outline }: Digit, x: number, y: number): boolean {
  const at = (dx: number, dy: number) => ((y + dy) * image.width + x + dx) * 4;
  const { data } = image;
  return strokes.every(([dx, dy]) => { const i = at(dx, dy); return Math.min(data[i]!, data[i + 1]!, data[i + 2]!) >= STROKE; })
    && outline.every(([dx, dy]) => { const i = at(dx, dy); return Math.max(data[i]!, data[i + 1]!, data[i + 2]!) <= OUTLINE; });
}

/** The digits in the cell at (x, y), left to right: "" when none is there exactly. */
export function exactDigits(image: ImageData, x: number, y: number): string {
  for (let dy = -SLACK; dy <= SLACK; dy++) {
    let text = "", from = x + FIRST[0], to = x + FIRST[1];
    for (;;) {
      let next: { digit: Digit; x: number } | undefined;
      for (let at = from; at <= to && !next; at++) {
        const digit = digits.find((d) => fits(image, d, at, y + dy + d.top));
        if (digit) next = { digit, x: at };
      }
      if (!next) break;
      text += next.digit.digit;
      const end = next.x + next.digit.width;
      [from, to] = [end + GAP[0] - 2, end + GAP[1] - 2];
    }
    if (text) return text;
  }
  return "";
}

/** An empty cell: its faint picture, and nothing as white as a count. */
function isEmpty(image: ImageData, x: number, y: number): boolean {
  let least = 255, most = 0;
  for (let py = y + COUNT_AREA.y; py < y + COUNT_AREA.y + COUNT_AREA.h; py++) for (let px = x + COUNT_AREA.x; px < x + COUNT_AREA.x + COUNT_AREA.w; px++) {
    const i = (py * image.width + px) * 4;
    const white = Math.min(image.data[i]!, image.data[i + 1]!, image.data[i + 2]!);
    least = Math.min(least, white);
    most = Math.max(most, white);
  }
  return most <= NO_COUNT && most - least >= PICTURE;
}

export function readCurrency(image: ImageData): PlacedSlot[] {
  const rows = upstream(image);
  if ((image.game ?? image).height !== HEIGHT) return rows;
  // Cells whose frame isn't seen have something over them.
  const unread = rows.filter((row) => row.count.kind === "unknown" && row.frameScore >= 0.8);
  const second = unread.length ? readTallCounts(image, unread, HEIGHT) : [];
  const exact = (value: number): Count => ({ kind: "exact", value });
  const counts = new Map<PlacedSlot, Count>();
  unread.forEach((row, i) => {
    const text = exactDigits(image, row.x, row.y), { text: other, more } = second[i]!;
    // Upstream's other reader must see the same, without a doubt it had itself: it knows "21.6K", this one doesn't.
    // One digit alone is never the start of such a count.
    if (text && text === other && (!more || text.length === 1)) counts.set(row, exact(Number(text)));
  });
  const read = rows.filter((row) => row.count.kind !== "unknown" && !(row.count.kind === "exact" && row.count.value === 0)).length + counts.size;
  if (read >= ENOUGH) for (const row of unread) if (!counts.has(row) && isEmpty(image, row.x, row.y)) counts.set(row, exact(0));
  return rows.map((row) => ({ ...row, count: counts.get(row) ?? row.count }));
}
