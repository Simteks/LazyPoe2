import { describe, expect, it } from "vitest";
import data from "../data/mod-data.json";
import type { ItemRules } from "./item-rules";
import type { ModData } from "./possible-mods";
import { baseOf, knownLines, tooltipMarks, type ReadTooltip, type TooltipColors } from "./tooltip-marks";

const mods = data as unknown as ModData;
const COLORS: TooltipColors = { tierLabels: true, tiers: [1, 2], tierColor: "#ffc53d", good: "#00ff00", fair: "#ffaa00", low: "#ff0000" };
const PITCH = 29.6;

/** A tooltip as Windows' OCR reads it: capitals. Each modifier: its lines, and the tier beside them. */
function tooltip(base: string, list: { lines: string[]; tier: number | null }[]): ReadTooltip {
  const line = (text: string, y: number) => ({ text: text.toUpperCase(), x: 200, y: y - 9, width: 400, height: 18 });
  const lines = [line("Made Up", 28), line(base, 58), line("Item Level 82", 105)];
  const tiers: ReadTooltip["tiers"] = [];
  let y = 280;
  for (const mod of list) {
    tiers.push({ y: y + (mod.lines.length * PITCH) / 2, tier: mod.tier });
    for (const text of mod.lines) {
      lines.push(line(text, y + PITCH / 2));
      y += PITCH;
    }
  }
  return { width: 900, reads: [lines], tiers };
}
const one = (text: string, tier: number | null) => ({ lines: text.split("\n"), tier });
const found = (read: ReadTooltip) => knownLines(read, mods, undefined).map((k) => `T${k.tier} ${k.def.text}`);
const rule = (type: string, marks: object): ItemRules => ({ mode: "global", rules: [{ type, itemClass: "", ...marks }] });

describe("the game's tooltip, checked against the data", () => {
  it("knows a line whose text, range and tier agree", () => {
    const read = tooltip("Cinched Boots", [one("30% increased Movement Speed", 2), one("+118(100-119) to maximum Life", 3), one("+43(41-45)% to Cold Resistance", 1)]);
    expect(baseOf(read, mods)).toBe("Cinched Boots");
    expect(found(read)).toEqual(["T2 30% increased Movement Speed", "T3 +(100-119) to maximum Life", "T1 +(41-45)% to Cold Resistance"]);
  });

  it("leaves a line alone when one of the three disagrees", () => {
    const only = (text: string, tier: number | null) => found(tooltip("Cinched Boots", [one(text, tier)]));
    expect(only("+118(100-119) to maximum Life", 2)).toEqual([]); // another tier
    expect(only("+118(100-118) to maximum Life", 3)).toEqual([]); // another range
    expect(only("+218(100-119) to maximum Life", 3)).toEqual([]); // a roll outside of it
    expect(only("+118 to maximum Life", 3)).toEqual([]); // the range not read
    expect(only("+118(100-119) to maximum Mana", 3)).toEqual([]); // another modifier
    expect(only("+5 to Level of all Melee Skills", 1)).toEqual([]); // not on boots
    expect(only("+118(100-119) to maximum Life", null)).toEqual([]); // "I", "CoW", the cursor over it
  });

  it("does nothing for an item it doesn't know", () => {
    expect(found(tooltip("Winged Slippers", [one("+118(100-119) to maximum Life", 3)]))).toEqual([]);
  });

  it("takes the two lines of a hybrid together, never its life for the simple one", () => {
    const hybrid = "36(33-38)% increased Armour and Evasion\n+35(33-41) to maximum Life";
    const read = tooltip("Cryptic Helm", [one(hybrid, 2), one("+107(100-119) to maximum Life", 4)]);
    const known = knownLines(read, mods, undefined);
    expect(known.map((k) => k.def.text.split("\n").length)).toEqual([2, 1]);
    expect(known[0]!.bottom - known[0]!.top).toBeCloseTo(2 * PITCH);
    // Its first line unreadable: nothing at all.
    read.reads[0] = read.reads[0]!.filter((l) => !l.text.includes("ARMOUR"));
    expect(found(read)).toEqual(["T4 +(100-119) to maximum Life"]);
  });

  it("takes what one read missed from another", () => {
    const read = tooltip("Cinched Boots", [one("+43(41-45)% to Cold Resistance", 1)]);
    const cut = read.reads[0]!.map((l) => ({ ...l, text: l.text.replace("+43(41-45)% ", "") }));
    expect(found({ ...read, reads: [cut] })).toEqual([]);
    expect(found({ ...read, reads: [cut, read.reads[0]!] })).toHaveLength(1);
  });
});

describe("colours", () => {
  const read = tooltip("Cinched Boots", [one("+18(15-20)% to Fire Resistance", null), one("30% increased Movement Speed", 2), one("+118(100-119) to maximum Life", 3), one("+43(41-45)% to Cold Resistance", 1)]);
  const at = (i: number) => 280 + i * PITCH;

  it("a line by the user's mark, a label by its tier, each on its own", () => {
    const marks = tooltipMarks(read, mods, rule("# to maximum life", { good: [1, 3] }), COLORS);
    expect(marks.lines).toEqual([{ top: expect.closeTo(at(2)), bottom: expect.closeTo(at(3)), color: "#00ff00" }]);
    // T2 and T1, neither marked; not T3, nor the implicit.
    expect(marks.labels.map((l) => l.color)).toEqual(["#ffc53d", "#ffc53d"]);
    expect(marks.labels.map((l) => l.y)).toEqual([expect.closeTo(at(1.5)), expect.closeTo(at(3.5))]);
  });

  it("no mark for this tier, no colour", () => {
    expect(tooltipMarks(read, mods, rule("# to maximum life", { good: [1, 2] }), COLORS).lines).toEqual([]);
    expect(tooltipMarks(read, mods, undefined, COLORS).lines).toEqual([]);
  });

  it("follows the options: other tiers, or none", () => {
    expect(tooltipMarks(read, mods, undefined, { ...COLORS, tiers: [3] }).labels).toHaveLength(1);
    expect(tooltipMarks(read, mods, undefined, { ...COLORS, tiers: [] }).labels).toEqual([]);
    expect(tooltipMarks(read, mods, undefined, { ...COLORS, tierLabels: false }).labels).toEqual([]);
  });

  it("a doubtful line gets no gold label either", () => {
    expect(tooltipMarks(tooltip("Cinched Boots", [one("+43(41-46)% to Cold Resistance", 1)]), mods, undefined, COLORS).labels).toEqual([]);
  });
});
