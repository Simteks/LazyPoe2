/**
 * Colours on the game's own advanced tooltip (Alt held): which lines get the colour of the user's
 * tier marks, and which tier labels ("T1") are highlighted. src-tauri/src/tooltip.rs reads the
 * tooltip; here every line is checked against the game's data. A line counts only when its text, the
 * range it shows and the tier beside it are those of one modifier of this base. An implicit has no
 * tier: its text and its range must be those of this base's own implicit. Anything else is left as
 * the game shows it: no colour rather than a wrong one.
 *
 * Waystones and tablets are recognised the same way, but take the marks of the map check: by line,
 * whatever the tier.
 */
import baseImplicits from "../data/base-implicits.json";
import { classLabel, knownStat, statKey } from "./french";
import { gradeOf, implicitGrade, ruleFor, ruleKey, type Grade, type ItemRules } from "./item-rules";
import type { ParsedItem } from "./parser";
import { activeMark, type Mark } from "./map-check";
import { canSpawn, type BaseDef, type ModData, type ModDef } from "./possible-mods";
import type { MapProfile } from "../settings";
import { charCounts, similarity, similarityBound, type ScreenLine } from "./screen-read";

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
  /** As the game writes it, with the values read. */
  text: string;
  grade?: Grade;
}

export interface KnownImplicit {
  top: number;
  bottom: number;
  /** As the game writes it, with the value read: "+29(20-30) to Spirit". */
  text: string;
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
  /** The text these letters and numbers are from. */
  text: string;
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
  return { def, text, tier, letters: letters(rest), numbers };
}

const sameNumbers = (shown: Shown[], known: Wanted["numbers"]) =>
  shown.length === known.length &&
  known.every((k, i) => {
    const s = shown[i]!;
    // The roll outside of its own range: a digit misread.
    return "range" in k ? s.range === k.range && s.value >= k.from && s.value <= k.to : s.range === undefined && s.value === k.value;
  });

/** Waystones and tablets: their lines take the map check's marks. */
const isMap = (base: BaseDef) => base.domain === "area" || base.domain === "tablet";

/**
 * What the game writes when a tablet's "(1-2)" or "(1-3)" rolls 1, where it isn't the same words with
 * a 1: from the game's own texts (RePoE, tablet_stat_descriptions).
 */
const ROLLED_ONE: [RegExp, string][] = [
  [/^Map contains \(1-\d\) additional (Strongbox|Shrine|Essence|Azmeri Spirit)(?:es|s)$/, "Map contains an additional $1"],
  [/^Unstable Breaches in Map spawn \(1-\d\) additional Rare Monsters when Stabilised$/, "Unstable Breaches in Map spawn an additional Rare Monster when Stabilised"],
  [/^The first \(1-\d\) unearthed Runic Monsters will be Rare Monsters in Map$/, "The first unearthed Runic Monster will be a Rare Monster in Map"],
  [/^Expeditions contain \(1-\d\) Additional Verisium Sentries in Map$/, "Expeditions contain 1 Additional Verisium Sentry in Map"],
  [/^Expeditions contain \(1-\d\) buried Strongboxes in Map$/, "Expeditions contain 1 buried Strongbox in Map"],
  [/^Expeditions contain \(1-\d\) Vaal Relics in Map$/, "Expeditions contain 1 Vaal Relic in Map"],
  [/^Ritual Altars in Map allow rerolling Favours \(1-\d\) additional times$/, "Ritual Altars in Map allow rerolling Favours an additional time"],
];
function rolledOne(text: string): string | undefined {
  const found = ROLLED_ONE.find(([many]) => many.test(text));
  return found && text.replace(...found);
}

/** The game doesn't always show a waystone's lines in the data's order ("Ailment Threshold", then "Stun Threshold"). */
function otherOrders(text: string): string[] {
  const orders = (lines: string[]): string[][] => (lines.length < 2 ? [lines] : lines.flatMap((l, i) => orders(lines.filter((_, k) => k !== i)).map((rest) => [l, ...rest])));
  return orders(text.split("\n")).map((lines) => lines.join("\n")).filter((t) => t !== text);
}

const pools = new WeakMap<ModData, { stamp: string; byKind: Map<string, Wanted[]>; made: Map<string, Wanted> }>();
/** Bases with the same tags have the same modifiers. */
const kindOf = (base: BaseDef) => `${base.domain} ${base.tags.join()}`;
/** Every tier of every modifier this base can have, numbered as the game does. */
function poolOf(baseName: string, data: ModData): Wanted[] {
  let kept = pools.get(data);
  // The same object gets newer data.
  if (!kept || kept.stamp !== data.generatedAt) pools.set(data, (kept = { stamp: data.generatedAt, byKind: new Map(), made: new Map() }));
  const base = data.bases[baseName]!;
  const known = kept.byKind.get(kindOf(base));
  if (known) return known;
  const { made } = kept;
  const list: Wanted[] = [];
  for (const mods of [data.mods, data.desecrated]) {
    const families = new Map<string, ModDef[]>();
    for (const def of mods) {
      if ((def.kind !== "prefix" && def.kind !== "suffix") || !canSpawn(def, base)) continue;
      const key = `${def.kind} ${def.type}`;
      families.set(key, [...(families.get(key) ?? []), def]);
    }
    const want = (def: ModDef, tier: number, text: string) => {
      const key = `${def.id} ${tier} ${text}`;
      let one = made.get(key);
      if (one?.def !== def) made.set(key, (one = wanted(def, tier, text)));
      return one;
    };
    for (const family of families.values()) {
      family.sort((a, b) => b.level - a.level);
      family.forEach((def, i) => {
        list.push(want(def, i + 1, def.text));
        if (isMap(base)) for (const text of otherOrders(def.text)) list.push(want(def, i + 1, text));
        if (def.was) list.push(want(def, i + 1, def.was));
        const one = base.domain === "tablet" ? rolledOne(def.text) : undefined;
        if (one) list.push(want(def, i + 1, one));
      });
    }
  }
  kept.byKind.set(kindOf(base), list);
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

const WAYSTONE = /^Waystone \(Tier (\d+)\)$/;
/**
 * The bases an item can be: of the sixteen waystones, whose names only differ by their number, the one
 * whose number is read. Reads that don't agree on it: none of them.
 */
function basesFor(read: ReadTooltip, data: ModData): string[] {
  const titles = read.reads.flatMap((lines) => rowsOf(lines, read.width, -Infinity, read.title_lines === 1 ? 50 : 90));
  const tiers = new Set(titles.flatMap((r) => /TIER\W{0,3}(\d{1,2})(?!\d)/i.exec(r.text)?.[1] ?? []));
  const tier = tiers.size === 1 ? [...tiers][0] : undefined;
  return Object.keys(data.bases).filter((name) => {
    const own = WAYSTONE.exec(name)?.[1];
    return !own || own === tier;
  });
}

/**
 * The base inside a magic item's name: "Tempered Mortuary Sword of Celebration". The name has to be
 * a prefix the game has or none, a base, and a suffix the game has or none. Two different bases that
 * fit ("Runic" + "Shortsword" or "Runic Shortsword"): none is taken.
 */
function magicBaseOf(titles: string[], bases: string[], data: ModData): string | undefined {
  const { prefix, suffix } = namesOf(data);
  const alike = (a: string, b: string) => a === b || (b.length > 4 && similarity(a, b) >= 0.85);
  const fits: { name: string; score: number }[] = [];
  const names = bases.map((name) => ({ name, wantedName: letters(name) }));
  for (const title of new Set(titles)) {
    const ends = ["", ...suffix.filter((n) => n.length < title.length && alike(title.slice(-n.length), n))];
    const starts = ["", ...prefix.filter((n) => n.length < title.length && alike(title.slice(0, n.length), n))];
    const middles = new Set(ends.flatMap((e) => starts.map((s) => title.slice(s.length, title.length - e.length))));
    for (const middle of middles) {
      if (middle.length < 3) continue;
      const counts = charCounts(middle);
      for (const { name, wantedName } of names) {
        if (Math.abs(wantedName.length - middle.length) > 2 || similarityBound(middle, counts, wantedName, charCounts(wantedName)) < 0.87) continue;
        const score = similarity(middle, wantedName);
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
  const bases = basesFor(read, data);
  if (read.title_lines === 1) return magicBaseOf(read.reads.flatMap((lines) => rowsOf(lines, read.width, -Infinity, 50)).map((r) => letters(r.text)), bases, data);
  const heads = read.reads.flatMap((lines) => rowsOf(lines, read.width, -Infinity, 90)).map((r) => ({ text: letters(r.text), counts: charCounts(letters(r.text)) }));
  let best: { name: string; score: number } | undefined;
  let rival = 0;
  const tagsOf = (name: string) => data.bases[name]!.tags.join();
  for (const name of bases) {
    const wantedName = letters(name);
    // Under 0.8, a name is neither the one taken (0.85) nor a rival of it (0.05 less): not compared.
    const counts = charCounts(wantedName);
    const score = Math.max(
      0,
      ...heads.map((h) => (Math.abs(h.text.length - wantedName.length) > 3 || similarityBound(h.text, h.counts, wantedName, counts) < 0.79 ? 0 : similarity(h.text, wantedName))),
    );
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

/** Added by the game after a waystone's modifier without numbers: "… — Unscalable Value". */
const UNSCALABLE = "UNSCALABLEVALUE";
const scalable = (shape: string) => (shape.length > UNSCALABLE.length && similarity(shape.slice(-UNSCALABLE.length), UNSCALABLE) >= 0.8 ? shape.slice(0, -UNSCALABLE.length) : shape);

/**
 * The most tiers a waystone's modifier has. The game doesn't number them from the bottom: the ones of a
 * tier 15 waystone, second in the data, are "T1", and a tier 1 waystone's have been "T4". A waystone has
 * only one of them anyway: its text and its range are enough to know it.
 */
const WAYSTONE_TIERS = 4;

/** The modifier a text is, with the tier shown beside it; undefined when none or several fit. */
function identify(texts: string[], tier: number, pool: Wanted[], base: BaseDef): { def: ModDef; text: string } | undefined {
  const map = isMap(base);
  const isTier = (w: Wanted) => (base.domain === "area" ? tier <= WAYSTONE_TIERS : w.tier === tier);
  const found: { w: Wanted; numbers: Shown[]; score: number }[] = [];
  for (const text of texts) {
    const { numbers, rest } = shownNumbers(text);
    const shape = map ? scalable(letters(rest)) : letters(rest);
    for (const w of pool) {
      if (Math.abs(w.letters.length - shape.length) > 4 || !sameNumbers(numbers, w.numbers)) continue;
      const score = similarity(shape, w.letters);
      if (score >= 0.9) found.push({ w, numbers, score: isTier(w) ? score : -score });
    }
  }
  const best = Math.max(0, ...found.map((f) => Math.abs(f.score)));
  const close = found.filter((f) => Math.abs(f.score) >= best - 0.05);
  // Two modifiers fit, or the tier is another one's: nothing is sure.
  if (!close.length || close.some((f) => f.score < 0)) return undefined;
  // A tablet can have one line from two modifiers: the map check marks the line.
  if (new Set(close.map(({ w }) => (map ? ruleKey(w.text) : `${w.def.kind} ${ruleKey(w.def.text)}`))).size !== 1) return undefined;
  const { w, numbers } = close[0]!;
  return { def: w.def, text: withValues(w.text, numbers) };
}

/** The modifiers known for sure, each with its tier and the user's mark. */
export function knownLines(read: ReadTooltip, data: ModData, rules: ItemRules | undefined, baseName = baseOf(read, data)): KnownLine[] {
  if (!baseName) return [];
  const base = data.bases[baseName]!;
  const pool = poolOf(baseName, data);
  const itemClass = classLabel(base.itemClass);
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
      const found = identify(together(lines), label.tier, pool, base);
      if (!found) continue;
      const { def } = found;
      fits.push({ y: label.y, tier: label.tier, top, bottom: top + n * PITCH, ...found, grade: isMap(base) ? undefined : gradeOf(ruleFor(rules, ruleKey(def.text), itemClass), label.tier) });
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

const IMPLICITS: Record<string, string[] | undefined> = baseImplicits.bases;

/** The data's text with the values on screen: "+(20-30) to Spirit" → "+29(20-30) to Spirit". */
function withValues(text: string, shown: Shown[]): string {
  let i = 0;
  return text.replace(DATA, (all, from?: string) => {
    const { value } = shown[i++]!;
    return from === undefined ? all : `${from.startsWith("-") ? "-" : ""}${value}${all}`;
  });
}

/**
 * The base's own implicits known for sure, with the user's mark for their value. The value decides the
 * colour, so two reads must agree on it: a digit misread can stay inside the range.
 */
export function knownImplicits(read: ReadTooltip, data: ModData, rules: ItemRules | undefined, baseName = baseOf(read, data)): KnownImplicit[] {
  const own = baseName ? IMPLICITS[baseName] : undefined;
  if (!baseName || !own) return [];
  const itemClass = classLabel(data.bases[baseName]!.itemClass);
  const labels = [...read.tiers].sort((a, b) => a.y - b.y);
  const first = labels.findIndex((l) => l.tier);
  // Implicits are above every modifier.
  const above = first < 0 ? labels : labels.slice(0, first);
  const rows = read.reads.map((lines) => rowsOf(lines, read.width, 80, Infinity));
  const pool = poolOf(baseName, data);
  const item: ParsedItem = { language: "en", itemClass, rarity: "Rare", baseType: baseName, corrupted: false, unidentified: false, isAdvancedCopy: true, runes: [], enchants: [], mods: [] };
  const tablet = data.bases[baseName]!.domain === "tablet";
  const known: KnownImplicit[] = [];
  for (const text of own) {
    const target = wanted({ text } as ModDef, 0, text);
    // A modifier with the very same text, its tier under the cursor, would look like the implicit.
    if (pool.some((w) => w.letters === target.letters && JSON.stringify(w.numbers) === JSON.stringify(target.numbers)) && !apart(labels, first, read, data, baseName)) continue;
    const fits: KnownImplicit[] = [];
    for (const label of above) {
      for (let n = 1; n <= MAX_LINES; n++) {
        const top = label.y - (n * PITCH) / 2;
        const votes = rows.flatMap((seen) => {
          const lines = Array.from({ length: n }, (_, i) => seen.filter((row) => Math.abs(row.y - top - (i + 0.5) * PITCH) <= OFF).map((row) => row.text));
          if (lines.some((l) => l.length !== 1)) return [];
          const { numbers, rest } = shownNumbers(lines.flat().join(" "));
          if (similarity(letters(rest), target.letters) < 0.9) return [];
          if (tablet) return usesLeft(numbers, target.numbers) ? [text.replace(/\d+ uses/, `${numbers[0]!.value} ${numbers[0]!.value === 1 ? "use" : "uses"}`)] : [];
          return sameNumbers(numbers, target.numbers) ? [withValues(text, numbers)] : [];
        });
        if (votes.length < Math.min(2, rows.length) || new Set(votes).size !== 1) continue;
        fits.push({ top, bottom: top + n * PITCH, text: votes[0]! });
      }
    }
    if (fits.length === 1 && tablet) known.push(fits[0]!);
    else if (fits.length === 1) known.push(...graded(fits[0]!, item, data, rules));
  }
  return known.sort((a, b) => a.top - b.top);
}

/** A tablet's "10 uses remaining" goes down as it is used, without a range. */
const usesLeft = (shown: Shown[], [full]: Wanted["numbers"]) =>
  shown.length === 1 && shown[0]!.range === undefined && !!full && "value" in full && Number.isInteger(shown[0]!.value) && shown[0]!.value >= 1 && shown[0]!.value <= full.value;

/** Whether the first modifier is known and doesn't follow the line above it: a group ends between the two. */
function apart(labels: ReadTooltip["tiers"], first: number, read: ReadTooltip, data: ModData, baseName: string): boolean {
  const next = first > 0 && knownLines(read, data, undefined, baseName).find((k) => k.y === labels[first]!.y);
  // Modifiers follow each other without a gap.
  return !!next && next.top - (labels[first - 1]!.y + PITCH / 2) > PITCH / 5;
}

/** Its mark; an implicit of several stats has one for each line. */
function graded(found: KnownImplicit, item: ParsedItem, data: ModData, rules: ItemRules | undefined): KnownImplicit[] {
  const lines = found.text.split("\n");
  const rows = Math.round((found.bottom - found.top) / PITCH);
  if (lines.length === 1 || knownStat(statKey(lines.join(" ")), data, item)) return [{ ...found, grade: implicitGrade(lines.join(" "), item, data, rules) }];
  // One of its lines is cut in two: which rows are whose isn't guessed.
  if (rows !== lines.length) return [found];
  return lines.map((text, i) => ({ text, top: found.top + i * PITCH, bottom: found.top + (i + 1) * PITCH, grade: implicitGrade(text, item, data, rules) }));
}

/** The colour of each mark of the map check: those of the tier marks, from the worst to the best. */
const MAP_GRADES: Record<Mark, Grade> = { brick: "low", danger: "fair", wanted: "good" };

/** A waystone's or a tablet's modifier, with the mark of each of its lines. */
function mapGraded(found: { top: number; bottom: number; text: string }, data: ModData, profile: MapProfile): { top: number; bottom: number; grade?: Grade }[] {
  const grades = found.text.split("\n").map((line) => activeMark(line, profile, (l) => knownStat(l, data))).map((mark) => mark && MAP_GRADES[mark]);
  const { top, bottom } = found;
  if (new Set(grades).size === 1) return [{ top, bottom, grade: grades[0] }];
  // One of its lines is cut in two: which rows are whose isn't guessed.
  if (Math.round((bottom - top) / PITCH) !== grades.length) return [];
  return grades.map((grade, i) => ({ top: top + i * PITCH, bottom: top + (i + 1) * PITCH, grade }));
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

/**
 * What to colour: a line by its mark, a tier label by its tier, each on its own. An implicit's "I" stays as it is.
 * `maps`: the profile whose map marks colour waystones and tablets; undefined when the map check is off.
 * Their tier labels stay as they are: a tablet's modifiers have one tier only, a waystone's are nearly all "T1".
 */
export function tooltipMarks(read: ReadTooltip, data: ModData, rules: ItemRules | undefined, colors: TooltipColors, maps?: MapProfile): TooltipMarks {
  const base = baseOf(read, data);
  const known = knownLines(read, data, rules, base);
  const implicits = knownImplicits(read, data, rules, base);
  const map = !!base && isMap(data.bases[base]!);
  const marked: { top: number; bottom: number; grade?: Grade }[] = map ? (maps ? [...implicits, ...known].flatMap((k) => mapGraded(k, data, maps)) : []) : [...implicits, ...known];
  return {
    base: !!base,
    known: known.length,
    missed: read.tiers.filter((t) => t.tier && !known.some((k) => k.y === t.y)).map((t) => t.tier!),
    lines: marked.flatMap((k) => (k.grade ? [{ top: k.top, bottom: k.bottom, color: colors[k.grade] }] : [])),
    labels: colors.tierLabels && !map ? known.filter((k) => colors.tiers.includes(k.tier)).map((k) => ({ y: k.y, color: colors.tierColor })) : [],
  };
}

/**
 * Gets the modifiers of every kind of base ready, one kind per step, so that the first tooltip read is
 * matched as fast as the next ones. The caller spreads the steps out.
 */
export function* getReady(data: ModData, rules: ItemRules | undefined, colors: TooltipColors): Generator<void> {
  const line = (text: string, y: number): ScreenLine => ({ text, x: 300, y: y - 10, width: 300, height: 20 });
  // Made up: a rare item, then a magic one, each with an implicit.
  for (const [title_lines, title] of [[2, "Solar Amulet"], [1, "Solar Amulet of Legend"]] as const) {
    const lines = [line(title, title_lines * 30 - 5), line("+12(10-15) to Spirit", 200), line("+30(30-39) to maximum Life", 300)];
    tooltipMarks({ width: 900, title_lines, reads: [lines, lines], tiers: [{ y: 200, tier: null }, { y: 300, tier: 1 }] }, data, rules, colors);
    yield;
  }
  const kinds = new Map(Object.entries(data.bases).map(([name, base]) => [kindOf(base), name]));
  for (const name of kinds.values()) {
    poolOf(name, data);
    yield;
  }
}
