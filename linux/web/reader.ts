// The Currency tab's reader: upstream's (src/wealth/reader.ts), then a closer look at what it left
// unread in a 1440 px high game. Upstream compares the digits with ones resized from other window
// heights, and doubts many; the empty cells with pictures of them, which it doesn't have for all.
//
// `digits-1440.json` has the digits as the game draws them at that height and the default text size, white
// with a black outline over the item's art: samples of each from a real screenshot (December 30, 2026), as
// the game puts them between pixels too. A pixel is its brightness, 255 where the art shows.
// At another size or height nothing here fits, and upstream's answer stays.
import type { Count } from "../../src/wealth/count";
import type { ImageData } from "../../src/wealth/glyphs";
import { readCurrency as upstream, type PlacedSlot } from "../../src/wealth/reader";
import { readTallCounts, type Reading } from "../../src/wealth/tall-digits";
import shapes from "./digits-1440.json";

// Everything else as upstream has it, for the reader of the other tabs: `readCurrency` below goes before theirs.
export * from "../../src/wealth/reader";

const HEIGHT = 1440;
/** Lowest match for a digit. In the real screenshot, each cell read without its own samples: 0.78 or more on
 * a digit, over the brightest art too; 0.62 at most on anything else. */
const MIN_MATCH = 0.72;
/** For a "1", which any bright line in the art looks like: 0.94 or more on a real one. */
const MIN_ONE = 0.85;
/** After the last digit, a match from here on may be one more in bright art: 0.51 at most without one. */
const MAX_AFTER = 0.6;
/** How much better than any other digit it must match, to be believed without upstream's reader. */
const MIN_LEAD = 0.05;
/** The stem of a "K" after the digits: this many white pixels in a column (it has 13), this far from the last digit at most. */
const STEM = 8;
const STEM_WHITE = 180;
const STEM_OUTLINE = 120;
const STEM_AWAY = 28;
/** A digit's strokes are at least this white on average (of 255): 182 or more in the real screenshot. */
const MIN_WHITE = 150;
/** Brightness of a sample's strokes, and its value where the art shows. */
const STROKE = 125;
const ART = 255;
/** Where the first digit can start in its cell, and how far the next one can be from the last one's end. */
const FIRST = [14, 19] as const;
const GAP = [-3, 3] as const;
const MAX_DIGITS = 6;
/** Between two pixels: each sample is also tried moved by these shares of one. */
const MOVED = [0, 1 / 3, 2 / 3];
/** The cell found can be this far from its place, in height. */
const SLACK = 2;
/** The part of a cell counts are drawn in, and how white it is at most without one: the pictures of
 * the empty cells reach 80, a count 248. */
const COUNT_AREA = { x: 12, y: 12, w: 48, h: 26 };
const NO_COUNT = 120;
/** The faint picture of an empty cell varies at least this much there (45 to 80): an even dark area may
 * be something over the cell. */
const PICTURE = 30;
/** Lowest match of a cell's frame: for a count, that both readers must see, and for an empty cell (less may
 * be something over it). The Scroll of Wisdom's has 0.79. */
const COUNT_FRAME = 0.7;
const EMPTY_FRAME = 0.8;
/** Counts read in the same image before a cell without one is taken for empty: the screen isn't dimmed. */
const ENOUGH = 3;

interface Sample { digit: string; top: number; width: number; x: Int32Array; y: Int32Array; /** Around their average. */ value: Float64Array; norm: number; stroke: Uint8Array }

const samples: Sample[] = Object.entries(shapes).flatMap(([digit, all]) => all.flatMap(({ top, width, data }) => {
  const raw = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
  return MOVED.map((by): Sample => {
    const x: number[] = [], y: number[] = [], value: number[] = [];
    for (let py = 0; py < raw.length / width; py++) for (let px = 0; px < width + (by ? 1 : 0); px++) {
      const at = (i: number) => (i < 0 || i >= width ? ART : raw[py * width + i]!);
      const own = at(px), left = by ? at(px - 1) : own;
      if (own === ART && left === ART) continue;
      x.push(px); y.push(py);
      // Beside the sample's edge: its outline goes on.
      value.push((own === ART ? left : own) * (1 - by) + (left === ART ? own : left) * by);
    }
    const mean = value.reduce((sum, v) => sum + v, 0) / value.length;
    const around = Float64Array.from(value, (v) => v - mean);
    return { digit, top, width: width + (by ? 1 : 0), x: Int32Array.from(x), y: Int32Array.from(y), value: around,
      norm: Math.sqrt(around.reduce((sum, v) => sum + v * v, 0)), stroke: Uint8Array.from(value, (v) => (v >= STROKE ? 1 : 0)) };
  });
}));

/** Correlation of the sample with the image there, 0 when its strokes aren't white. */
function match(image: ImageData, s: Sample, x: number, y: number): number {
  const n = s.value.length;
  let a = 0, aa = 0, ab = 0, white = 0, strokes = 0;
  for (let i = 0; i < n; i++) {
    const px = x + s.x[i]!, py = y + s.y[i]!;
    if (px < 0 || py < 0 || px >= image.width || py >= image.height) return 0;
    const o = (py * image.width + px) * 4, v = Math.min(image.data[o]!, image.data[o + 1]!, image.data[o + 2]!);
    a += v; aa += v * v; ab += v * s.value[i]!;
    if (s.stroke[i]) { white += v; strokes++; }
  }
  const spread = aa - (a * a) / n;
  return spread > 0 && white >= MIN_WHITE * strokes ? ab / (Math.sqrt(spread) * s.norm) : 0;
}

interface Drawn { text: string; /** Each digit is far from any other one, and nothing after them is as white and upright as a "K". */ clear: boolean }

/** The digits in the cell at (x, y), left to right: "" when none is there, or when one more, or a "K", may come after. */
export function drawnDigits(image: ImageData, x: number, y: number): Drawn {
  const none = { text: "", clear: false };
  let text = "", clear = true, last = { end: 0, y: 0 };
  let from: number = FIRST[0], to: number = FIRST[1], up = -SLACK, down = SLACK;
  while (text.length < MAX_DIGITS) {
    let best = { score: 0, digit: "", end: 0, dy: 0, top: 0 };
    const scores: Record<string, number> = {};
    for (const s of samples) for (let dy = up; dy <= down; dy++) for (let at = from; at <= to; at++) {
      const score = match(image, s, x + at, y + dy + s.top);
      if (score > (scores[s.digit] ?? 0)) scores[s.digit] = score;
      if (score > best.score) best = { score, digit: s.digit, end: at + s.width, dy, top: s.top };
    }
    if (best.score < (best.digit === "1" ? MIN_ONE : MIN_MATCH)) {
      const stem = (outlined: boolean) => stemAfter(image, x + last.end, y + last.y, outlined);
      return text && best.score < MAX_AFTER && !stem(true) ? { text, clear: clear && !stem(false) } : none;
    }
    if (Object.entries(scores).some(([digit, score]) => digit !== best.digit && score > best.score - MIN_LEAD)) clear = false;
    text += best.digit;
    last = { end: best.end, y: best.dy + best.top };
    [from, to] = [best.end + GAP[0], best.end + GAP[1]];
    // The digits of a count are on one line.
    [up, down] = [best.dy - 1, best.dy + 1];
  }
  return none;
}

/** Something white and upright to the right of (x, y), as the stem of a "K". `outlined`: only with the black
 * outline the game gives it, which bright art lacks but can also hide. */
function stemAfter(image: ImageData, x: number, y: number, outlined: boolean): boolean {
  const white = (px: number, py: number) => {
    const i = (py * image.width + px) * 4;
    return Math.min(image.data[i]!, image.data[i + 1]!, image.data[i + 2]!);
  };
  for (let px = x; px < x + STEM_AWAY; px++) {
    let run = 0;
    for (let py = y - 4; py < y + 20; py++) {
      run = white(px, py) >= STEM_WHITE && (!outlined || white(px - 2, py) <= STEM_OUTLINE) ? run + 1 : 0;
      if (run >= STEM) return true;
    }
  }
  return false;
}

/** The count at (x, y), when upstream's other reader sees the same; or alone, when that one lost its way in
 * the art and ours is clear (a last "1" could be the art's). Null: a doubt. That reader knows "21.6K", ours doesn't. */
export function drawnCount(image: ImageData, x: number, y: number, { text: other, more }: Reading): number | null {
  const { text, clear } = drawnDigits(image, x, y);
  if (!text) return null;
  // One digit alone is never the start of such a count.
  if (text === other && (!more || text.length === 1)) return Number(text);
  return clear && more && !/[.K]/.test(other) && other.length < text.length && !text.endsWith("1") ? Number(text) : null;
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
  const unread = rows.filter((row) => row.count.kind === "unknown" && row.frameScore >= COUNT_FRAME);
  const second = unread.length ? readTallCounts(image, unread, HEIGHT) : [];
  const exact = (value: number): Count => ({ kind: "exact", value });
  const counts = new Map<PlacedSlot, Count>();
  unread.forEach((row, i) => {
    const count = drawnCount(image, row.x, row.y, second[i]!);
    if (count !== null) counts.set(row, exact(count));
  });
  const read = rows.filter((row) => row.count.kind !== "unknown" && !(row.count.kind === "exact" && row.count.value === 0)).length + counts.size;
  if (read >= ENOUGH) for (const row of unread) if (!counts.has(row) && row.frameScore >= EMPTY_FRAME && isEmpty(image, row.x, row.y)) counts.set(row, exact(0));
  return rows.map((row) => ({ ...row, count: counts.get(row) ?? row.count }));
}
