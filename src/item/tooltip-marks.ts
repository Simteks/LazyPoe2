/**
 * Colours on the game's own advanced tooltip (Alt held): which lines get the colour of the user's
 * tier marks, and which tier labels ("T1") are highlighted. src-tauri/src/tooltip.rs reads the
 * tooltip; here every line is checked against the game's data. A line counts only when its text, the
 * range it shows and the tier beside it are those of one modifier of this base. Anything else is left
 * as the game shows it: no colour rather than a wrong one.
 */
import { classLabel } from "./french";
import { gradeOf, ruleFor, ruleKey, type Grade, type ItemRules } from "./item-rules";
import { canSpawn, type ModData, type ModDef } from "./possible-mods";
import { similarity, type ScreenLine } from "./screen-read";

export interface ReadTooltip {
  width: number;
  /** How many lines the title has: one for a magic item, two for a rare one; null: not known. */
  title_lines?: number | null;
  /** The text, read several times: each read misses lines now and then. */
  reads: ScreenLine[][];
  /** The tier column; no tier: an implicit's "I", a league's mark… */
  tiers: { y: number; tier: number | null }[];
}

export interface KnownLine {
  /** The middle of the tier label. */
  y: number;
  tier: number;
  /** The lines of the modifier. */
  top: number;
  bottom: number;
  def: ModDef;
  grade?: Grade;
}

/** Height of a line, at 1440 px. */
const PITCH = 29.6;
/** How far a line may be from its place beside its tier. */
const OFF = 8;
/** The side columns ("Prefix", "T1"). */
const LEFT = 88;
const RIGHT = 62;
const MAX_LINES = 4;

/** Letters only: Windows' OCR reads the small capitals as capitals, with stray spaces. */
const letters = (text: string) => text.toUpperCase().replace(/[^A-Z]/g, "");

interface Shown {
  value: number;
  range?: string;
}
const NUMBER = String.raw`[+-]?\d+(?:\.\d+)?`;
const SHOWN = new RegExp(String.raw`(${NUMBER})(?:\((${NUMBER})-(${NUMBER})\))?`, "g");
const DATA = new RegExp(String.raw`\((${NUMBER})-(${NUMBER})\)|(${NUMBER})`, "g");
const rangeOf = (a: string, b: string) => [Math.abs(Number(a)), Math.abs(Number(b))].sort((x, y) => x - y).join("-");

/** The numbers of a line on screen: "79(68-79)% increased…" → 79 in 68-79. */
function shownNumbers(text: string): { numbers: Shown[]; rest: string } {
  const numbers: Shown[] = [];
  const tight = text.replace(/\s*([(\-)])\s*(?=[\d)%])/g, "$1");
  const rest = tight.replace(SHOWN, (_, value: string, from?: string, to?: string) => {
    numbers.push({ value: Math.abs(Number(value)), range: from && to ? rangeOf(from, to) : undefined });
    return " ";
  });
  return { numbers, rest };
}

interface Wanted {
  def: ModDef;
  tier: number;
  letters: string;
  numbers: ({ range: string; from: number; to: number } | { value: number })[];
}
function wanted(def: ModDef, tier: number, text: string): Wanted {
  const numbers: Wanted["numbers"] = [];
  const rest = text.replace(DATA, (_, from?: string, to?: string, value?: string) => {
    if (from !== undefined && to !== undefined) {
      const [a, b] = [Math.abs(Number(from)), Math.abs(Number(to))].sort((x, y) => x - y);
      numbers.push({ range: `${a}-${b}`, from: a!, to: b! });
    } else numbers.push({ value: Math.abs(Number(value)) });
    return " ";
  });
  return { def, tier, letters: letters(rest), numbers };
}

const sameNumbers = (shown: Shown[], known: Wanted["numbers"]) =>
  shown.length === known.length &&
  known.every((k, i) => {
    const s = shown[i]!;
    // The roll outside of its own range: a digit misread.
    return "range" in k ? s.range === k.range && s.value >= k.from && s.value <= k.to : s.range === undefined && s.value === k.value;
  });

const pools = new WeakMap<ModData, { stamp: string; byBase: Map<string, Wanted[]> }>();
/** Every tier of every modifier this base can have, numbered as the game does. */
function poolOf(baseName: string, data: ModData): Wanted[] {
  let kept = pools.get(data);
  // The same object gets newer data.
  if (!kept || kept.stamp !== data.generatedAt) pools.set(data, (kept = { stamp: data.generatedAt, byBase: new Map() }));
  const known = kept.byBase.get(baseName);
  if (known) return known;
  const base = data.bases[baseName]!;
  const list: Wanted[] = [];
  for (const mods of [data.mods, data.desecrated]) {
    const families = new Map<string, ModDef[]>();
    for (const def of mods) {
      if ((def.kind !== "prefix" && def.kind !== "suffix") || !canSpawn(def, base)) continue;
      const key = `${def.kind} ${def.type}`;
      families.set(key, [...(families.get(key) ?? []), def]);
    }
    for (const family of families.values()) {
      family.sort((a, b) => b.level - a.level);
      family.forEach((def, i) => {
        list.push(wanted(def, i + 1, def.text));
        if (def.was) list.push(wanted(def, i + 1, def.was));
      });
    }
  }
  kept.byBase.set(baseName, list);
  return list;
}

/** Names of affixes, as letters: what may be before and after the base in a magic item's name. */
const affixNames = new WeakMap<ModData, { stamp: string; prefix: string[]; suffix: string[] }>();
function namesOf(data: ModData) {
  let kept = affixNames.get(data);
  if (!kept || kept.stamp !== data.generatedAt) {
    const names = (kind: string) => [...new Set([...data.mods, ...data.desecrated].filter((m) => m.kind === kind && m.name).map((m) => letters(m.name)))];
    affixNames.set(data, (kept = { stamp: data.generatedAt, prefix: names("prefix"), suffix: names("suffix") }));
  }
  return kept;
}

/**
 * The base inside a magic item's name: "Tempered Mortuary Sword of Celebration". The name has to be
 * a prefix the game has or none, a base, and a suffix the game has or none. Two different bases that
 * fit ("Runic" + "Shortsword" or "Runic Shortsword"): none is taken.
 */
function magicBaseOf(titles: string[], data: ModData): string | undefined {
  const { prefix, suffix } = namesOf(data);
  const alike = (a: string, b: string) => a === b || (b.length > 4 && similarity(a, b) >= 0.85);
  const fits: { name: string; score: number }[] = [];
  for (const title of new Set(titles)) {
    const ends = ["", ...suffix.filter((n) => n.length < title.length && alike(title.slice(-n.length), n))];
    const starts = ["", ...prefix.filter((n) => n.length < title.length && alike(title.slice(0, n.length), n))];
    const middles = new Set(ends.flatMap((e) => starts.map((s) => title.slice(s.length, title.length - e.length))));
    for (const middle of middles) {
      if (middle.length < 3) continue;
      for (const name of Object.keys(data.bases)) {
        const wantedName = letters(name);
        if (Math.abs(wantedName.length - middle.length) > 2) continue;
        const score = middle === wantedName ? 1 : similarity(middle, wantedName);
        if (score >= 0.88) fits.push({ name, score });
      }
    }
  }
  const best = Math.max(0, ...fits.map((f) => f.score));
  const close = fits.filter((f) => f.score >= best - 0.05);
  return new Set(close.map((f) => data.bases[f.name]!.tags.join())).size === 1 ? close[0]!.name : undefined;
}

/** The base named under a rare item's name, or inside a magic item's, when one is clearly the closest. */
export function baseOf(read: ReadTooltip, data: ModData): string | undefined {
  if (read.title_lines === 1) return magicBaseOf(read.reads.flatMap((lines) => rowsOf(lines, read.width, -Infinity, 50)).map((r) => letters(r.text)), data);
  const heads = read.reads.flatMap((lines) => rowsOf(lines, read.width, -Infinity, 90)).map((r) => letters(r.text));
  let best: { name: string; score: number } | undefined;
  let rival = 0;
  const tagsOf = (name: string) => data.bases[name]!.tags.join();
  for (const name of Object.keys(data.bases)) {
    const wantedName = letters(name);
    const score = Math.max(0, ...heads.map((h) => (Math.abs(h.length - wantedName.length) > 3 ? 0 : similarity(h, wantedName))));
    if (!best || score > best.score) {
      if (best && tagsOf(best.name) !== tagsOf(name)) rival = Math.max(rival, best.score);
      best = { name, score };
    } else if (tagsOf(best.name) !== tagsOf(name)) rival = Math.max(rival, score);
  }
  return best && best.score >= 0.85 && best.score - rival >= 0.05 ? best.name : undefined;
}

interface Row {
  y: number;
  text: string;
}
/** The rows of one read in the middle column: pieces at the same height are one line. */
function rowsOf(lines: ScreenLine[], width: number, from: number, to: number): Row[] {
  const rows: { y: number; parts: ScreenLine[] }[] = [];
  for (const line of lines) {
    const y = line.y + line.height / 2;
    if (y < from || y > to || line.x + line.width < LEFT || line.x > width - RIGHT) continue;
    const row = rows.find((r) => Math.abs(r.y - y) < PITCH / 2);
    if (row) row.parts.push(line);
    else rows.push({ y, parts: [line] });
  }
  return rows
    .map((r) => ({ y: r.y, text: r.parts.sort((a, b) => a.x - b.x).map((p) => p.text).join(" ") }))
    .sort((a, b) => a.y - b.y);
}

/** Every way to read these lines, one after the other. */
const together = (rows: string[][]): string[] => rows.reduce<string[]>((all, row) => all.flatMap((a) => row.map((b) => (a ? `${a} ${b}` : b))), [""]);

/** The modifier a text is, with the tier shown beside it; undefined when none or several fit. */
function identify(texts: string[], tier: number, pool: Wanted[]): ModDef | undefined {
  const found: { def: ModDef; score: number }[] = [];
  for (const text of texts) {
    const { numbers, rest } = shownNumbers(text);
    const shape = letters(rest);
    for (const w of pool) {
      if (Math.abs(w.letters.length - shape.length) > 4 || !sameNumbers(numbers, w.numbers)) continue;
      const score = similarity(shape, w.letters);
      if (score >= 0.9) found.push({ def: w.def, score: w.tier === tier ? score : -score });
    }
  }
  const best = Math.max(0, ...found.map((f) => Math.abs(f.score)));
  const close = found.filter((f) => Math.abs(f.score) >= best - 0.05);
  // Two modifiers fit, or the tier is another one's: nothing is sure.
  if (!close.length || close.some((f) => f.score < 0)) return undefined;
  return new Set(close.map((f) => `${f.def.kind} ${ruleKey(f.def.text)}`)).size === 1 ? close[0]!.def : undefined;
}

/** The modifiers known for sure, each with its tier and the user's mark. */
export function knownLines(read: ReadTooltip, data: ModData, rules: ItemRules | undefined, baseName = baseOf(read, data)): KnownLine[] {
  if (!baseName) return [];
  const pool = poolOf(baseName, data);
  const itemClass = classLabel(data.bases[baseName]!.itemClass);
  const rows = read.reads.map((lines) => rowsOf(lines, read.width, 80, Infinity));
  /** The texts read at this height, one per read. */
  const at = (y: number) => [...new Set(rows.flatMap((r) => r.filter((row) => Math.abs(row.y - y) <= OFF).map((row) => row.text)))];
  const labels = [...read.tiers].sort((a, b) => a.y - b.y);
  const known: (KnownLine | undefined)[] = labels.map((label) => {
    if (!label.tier) return undefined;
    // A label is at the middle of its modifier's lines.
    const fits: KnownLine[] = [];
    for (let n = 1; n <= MAX_LINES; n++) {
      const top = label.y - (n * PITCH) / 2;
      const lines = Array.from({ length: n }, (_, i) => at(top + (i + 0.5) * PITCH));
      if (lines.some((l) => !l.length)) continue;
      const def = identify(together(lines), label.tier, pool);
      if (def) fits.push({ y: label.y, tier: label.tier, top, bottom: top + n * PITCH, def, grade: gradeOf(ruleFor(rules, ruleKey(def.text), itemClass), label.tier) });
    }
    return fits.length === 1 ? fits[0] : undefined;
  });
  // Each line belongs to one modifier: two that share one, or a line left between two, are both unsure.
  const unsure = new Set<number>();
  for (let i = 0; i + 1 < known.length; i++) {
    const [a, b] = [known[i], known[i + 1]];
    if (a && b && Math.abs(a.bottom - b.top) > PITCH / 2) unsure.add(i).add(i + 1);
  }
  return known.filter((k, i): k is KnownLine => !!k && !unsure.has(i));
}

export interface TooltipColors {
  /** Highlights the tier labels themselves. */
  tierLabels: boolean;
  /** The tiers highlighted (1: T1…). */
  tiers: number[];
  tierColor: string;
  /** The colours of the user's tier marks. */
  good: string;
  fair: string;
  low: string;
}
export interface TooltipMarks {
  /** For the log: whether the item's base was recognised, and how many modifiers were. */
  base: boolean;
  known: number;
  /** The tiers read beside a line that isn't recognised, from the top. */
  missed: number[];
  /** Lines to colour, from the top of the tooltip. */
  lines: { top: number; bottom: number; color: string }[];
  /** Tier labels to colour, by their middle. */
  labels: { y: number; color: string }[];
}

/** What to colour: a line by its mark, a tier label by its tier, each on its own. */
export function tooltipMarks(read: ReadTooltip, data: ModData, rules: ItemRules | undefined, colors: TooltipColors): TooltipMarks {
  const base = baseOf(read, data);
  const known = knownLines(read, data, rules, base);
  return {
    base: !!base,
    known: known.length,
    missed: read.tiers.filter((t) => t.tier && !known.some((k) => k.y === t.y)).map((t) => t.tier!),
    lines: known.flatMap((k) => (k.grade ? [{ top: k.top, bottom: k.bottom, color: colors[k.grade] }] : [])),
    labels: colors.tierLabels ? known.filter((k) => colors.tiers.includes(k.tier)).map((k) => ({ y: k.y, color: colors.tierColor })) : [],
  };
}

