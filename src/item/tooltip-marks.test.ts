import { describe, expect, it } from "vitest";
import data from "../data/mod-data.json";
import type { ItemRules } from "./item-rules";
import type { ModData } from "./possible-mods";
import { implicitType } from "./item-rules";
import { baseOf, getReady, knownImplicits, knownLines, tooltipMarks, type ReadTooltip, type TooltipColors } from "./tooltip-marks";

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

  describe("a magic item, its base inside its name", () => {
    const magic = (title: string, list: { lines: string[]; tier: number | null }[] = []) => {
      const read = tooltip("", list);
      read.reads[0] = read.reads[0]!.filter((l) => l.y > 90);
      read.reads[0]!.unshift({ text: title.toUpperCase(), x: 120, y: 19, width: 600, height: 18 });
      return { ...read, title_lines: 1 };
    };
    it("finds the base between the affixes' names", () => {
      expect(baseOf(magic("Tempered Mortuary Sword of Celebration"), mods)).toBe("Mortuary Sword");
      expect(baseOf(magic("Mortuary Sword of Celebration"), mods)).toBe("Mortuary Sword");
      expect(baseOf(magic("Tempered Mortuary Sword"), mods)).toBe("Mortuary Sword");
      // "Striking" is a prefix's name too, but no base is just "Spear".
      expect(baseOf(magic("Striking Spear of Legend"), mods)).toBe("Striking Spear");
    });
    it("takes none when something in the name isn't known", () => {
      expect(baseOf(magic("Wobbly Mortuary Sword of Celebration"), mods)).toBeUndefined();
      expect(baseOf(magic("Mortuary Sword of Nothing at All"), mods)).toBeUndefined();
    });
    it("takes none when two different bases fit", () => {
      const twin = { ...mods, generatedAt: "twin", bases: { ...mods.bases, "Tempered Mortuary Sword": { ...mods.bases["Mortuary Sword"]!, tags: ["ring"] } } } as ModData;
      expect(baseOf(magic("Tempered Mortuary Sword of Celebration"), twin)).toBeUndefined();
      expect(baseOf(magic("Mortuary Sword of Celebration"), twin)).toBe("Mortuary Sword");
    });
    it("knows added damage by its two ranges, and says which tiers it missed", () => {
      const read = magic("Tempered Mortuary Sword of Celebration", [one("Adds 29(21-31) to 44(36-53) Physical Damage", 2), one("27(26-28)% increased Attack Speed", 1)]);
      expect(found(read)).toEqual(["T2 Adds (21-31) to (36-53) Physical Damage", "T1 (26-28)% increased Attack Speed"]);
      expect(tooltipMarks(read, mods, undefined, COLORS)).toMatchObject({ base: true, known: 2, missed: [] });
      const wrong = magic("Tempered Mortuary Sword of Celebration", [one("Adds 29(21-31) to 44(36-52) Physical Damage", 2), one("27(26-28)% increased Attack Speed", 1)]);
      expect(tooltipMarks(wrong, mods, undefined, COLORS)).toMatchObject({ known: 1, missed: [2] });
    });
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

describe("a base's own implicit", () => {
  const spirit = (line = "+29(20-30) to Spirit", tier: number | null = null) => tooltip("Conjurer Mantle", [one(line, tier), one("+128(120-139) to maximum Life", 6)]);
  const texts = (read: ReadTooltip) => knownImplicits(read, mods, undefined).map((k) => k.text);
  const byValue = rule(implicitType("# to spirit"), { values: { good: { from: 28 }, fair: { from: 25 }, low: { to: 24 } } });
  const colour = (read: ReadTooltip, rules = byValue) => tooltipMarks(read, mods, rules, COLORS).lines.map((l) => l.color);

  it("takes the colour of its value, and its label never turns gold", () => {
    expect(texts(spirit())).toEqual(["+29(20-30) to Spirit"]);
    expect(colour(spirit())).toEqual(["#00ff00"]);
    expect(colour(spirit("+26(20-30) to Spirit"))).toEqual(["#ffaa00"]);
    expect(colour(spirit("+20(20-30) to Spirit"))).toEqual(["#ff0000"]);
    const marks = tooltipMarks(spirit(), mods, byValue, { ...COLORS, tiers: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] });
    expect(marks.lines).toEqual([{ top: expect.closeTo(280), bottom: expect.closeTo(280 + PITCH), color: "#00ff00" }]);
    expect(marks.labels.every((l) => l.y > 280 + PITCH)).toBe(true);
    expect(marks).toMatchObject({ missed: tooltipMarks(spirit(), mods, undefined, COLORS).missed });
  });

  it("no colour without a rule of its own: not an affix's of the same text", () => {
    expect(colour(spirit(), rule("# to spirit", { good: [1, 10] }))).toEqual([]);
    expect(tooltipMarks(spirit(), mods, undefined, COLORS).lines).toEqual([]);
  });

  it("no colour when the text, the range, the value or the base disagrees", () => {
    expect(texts(spirit("+29(20-31) to Spirit"))).toEqual([]);
    expect(texts(spirit("+39(20-30) to Spirit"))).toEqual([]); // outside of its range
    expect(texts(spirit("+29 to Spirit"))).toEqual([]); // the range not read
    expect(texts(spirit("+29(20-30) to Strength"))).toEqual([]);
    expect(texts(spirit("+29(20-30) to Spirit", 2))).toEqual([]); // a tier: a modifier
    expect(texts(tooltip("Cinched Boots", [one("+29(20-30) to Spirit", null)]))).toEqual([]); // no implicit
    // Under a modifier: not an implicit's place.
    expect(texts(tooltip("Conjurer Mantle", [one("+128(120-139) to maximum Life", 6), one("+29(20-30) to Spirit", null)]))).toEqual([]);
  });

  it("two reads must agree on the value, which decides the colour", () => {
    const [a, b, c] = [29, 29, 23].map((n) => spirit(`+${n}(20-30) to Spirit`).reads[0]!);
    const lost = a!.filter((l) => !l.text.includes("SPIRIT"));
    const read = (...reads: ReadTooltip["reads"]) => texts({ ...spirit(), reads });
    expect(read(a!, b!, lost)).toEqual(["+29(20-30) to Spirit"]);
    expect(read(a!, b!, c!)).toEqual([]);
    expect(read(a!, lost, lost)).toEqual([]);
  });

  it("knows one without a range, and gives it its one colour", () => {
    const ring = tooltip("Iron Ring", [one("Adds 1 to 4 Physical Damage to Attacks", null)]);
    expect(colour(ring, rule(implicitType("adds # to # physical damage to attacks"), { values: { good: {} } }))).toEqual(["#00ff00"]);
  });

  it("a modifier with the very same text, its tier under the cursor, isn't taken for it", () => {
    // The same text can be a modifier of this amulet: only the gap under the implicits tells.
    const amulet = (gap: number) => {
      const read = tooltip("Stellar Amulet", [one("+6(5-7) to all Attributes", null), one("+43(41-45)% to Cold Resistance", 1)]);
      read.tiers[1]!.y += gap;
      for (const l of read.reads[0]!) if (l.text.includes("COLD")) l.y += gap;
      return texts(read);
    };
    expect(amulet(12)).toEqual(["+6(5-7) to all Attributes"]);
    expect(amulet(0)).toEqual([]);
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

describe("ready for the first press", () => {
  it("ends, and changes nothing in what is recognised", () => {
    const read: ReadTooltip = {
      width: 900,
      title_lines: 2,
      reads: [[{ text: "SOLAR AMULET", x: 300, y: 50, width: 200, height: 20 }, { text: "+12(10-15) TO SPIRIT", x: 300, y: 190, width: 200, height: 20 }]],
      tiers: [{ y: 200, tier: null }],
    };
    const before = JSON.stringify([tooltipMarks(read, mods, undefined, COLORS), knownImplicits(read, mods, undefined)]);
    expect([...getReady(mods, undefined, COLORS)].length).toBeGreaterThan(50);
    expect(JSON.stringify([tooltipMarks(read, mods, undefined, COLORS), knownImplicits(read, mods, undefined)])).toBe(before);
    expect(knownImplicits(read, mods, undefined)).toHaveLength(1);
  });
});
