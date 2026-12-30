import { describe, expect, it } from "vitest";
import data from "../data/mod-data.json";
import type { WaystoneStats } from "../settings";
import waystone from "./fixtures/ru/pairs/rare-waystone-corrupted.en.txt?raw";
import russian from "./fixtures/ru/pairs/rare-waystone-corrupted.ru.txt?raw";
import { mapSummary } from "./map-check";
import { parseItem } from "./parser";
import type { ModData } from "./possible-mods";
import { knownStats, tooltipMarks, type ReadTooltip, type TooltipColors } from "./tooltip-marks";
import { statRank, summaryRank } from "./waystone-stats";

const mods = data as unknown as ModData;
const COLORS: TooltipColors = { tierLabels: true, tiers: [1], tierColor: "#ffc53d", good: "#00ff00", fair: "#ffaa00", low: "#ff0000" };
const limits = (good: number, best: number) => ({ good, best });
const stats: WaystoneStats = { enabled: true, itemRarity: limits(20, 40), packSize: limits(20, 25), monsterRarity: limits(25, 43), effectiveness: limits(0, 13), dropChance: limits(0, 0) };

describe("a waystone's stats by the user's limits", () => {
  it("ranks from each limit up, 0 being never", () => {
    expect([19, 20, 39, 40].map((v) => statRank("itemRarity", v, stats))).toEqual([undefined, "good", "good", "best"]);
    expect([12, 13].map((v) => statRank("effectiveness", v, stats))).toEqual([undefined, "best"]);
    expect(statRank("dropChance", 130, stats)).toBeUndefined();
  });

  it("knows the map check's summary in the game's language", () => {
    for (const text of [waystone, russian]) {
      // Revives, rarity 25, pack size 17, monster rarity 23, effectiveness 13, drop chance 95.
      expect(mapSummary(parseItem(text)!).map((s) => summaryRank(s, stats))).toEqual([undefined, "good", undefined, undefined, "best", undefined]);
    }
    expect(summaryRank({ label: "Item Rarity", value: "+90%" }, undefined)).toBeUndefined();
  });
});

/** The tooltip of a real tier 15 waystone, 30 December 2026: its lines at their places, at 1440 px. */
describe("the same on the game's own tooltip", () => {
  const TOP = ["Monster Level: 79", "Revives Available: 0", "Item Rarity: +25%", "Monster Rarity: +60%", "Monster Effectiveness: +16%", "Waystone Drop Chance: +85%"];
  const line = (text: string, y: number) => ({ text: text.toUpperCase(), x: 400, y: y - 9, width: 300, height: 18 });
  const read = (top = TOP, base = "Waystone (Tier 15)", again = top): ReadTooltip => {
    const lines = (shown: string[]) => [line("Pain Control", 26), line(base, 56), ...shown.map((text, i) => line(text, 105 + i * 29.6)), line("Monsters are Armoured", 295)];
    return { width: 1144, title_lines: 2, reads: [lines(top), lines(again)], tiers: [{ y: 295, tier: 1 }] };
  };
  const maps = { name: "A", danger: [], wanted: [] };
  const colours = (tooltip: ReadTooltip, limits?: WaystoneStats, profile: typeof maps | undefined = maps) =>
    tooltipMarks(tooltip, mods, undefined, COLORS, profile, "en", limits).lines.map((l) => [Math.round((l.top + l.bottom) / 2), l.color]);

  it("reads each stat, and nothing else of the top", () => {
    expect(knownStats(read()).map((s) => [s.key, s.value])).toEqual([["itemRarity", 25], ["monsterRarity", 60], ["effectiveness", 16], ["dropChance", 85]]);
  });

  it("colours those over a limit, at their lines", () => {
    expect(colours(read(), stats)).toEqual([[164, COLORS.good], [194, COLORS.tierColor], [223, COLORS.tierColor]]);
    expect(colours(read())).toEqual([]);
  });

  it("takes the names from the only read that has them, a sign passing for a digit there", () => {
    const signs = TOP.map((l) => l.replace("+6", "46"));
    const values = TOP.map((l) => l.replace(/^.*: /, ""));
    const seen = read(signs, undefined, values);
    seen.reads.push(seen.reads[1]!);
    expect(knownStats(seen).map((s) => [s.key, s.value])).toEqual([["itemRarity", 25], ["monsterRarity", 60], ["effectiveness", 16], ["dropChance", 85]]);
  });

  it("leaves a value alone when the reads disagree or only one has it", () => {
    const keys = (text: string) => knownStats(read(TOP, undefined, TOP.map((l) => (l.startsWith("Monster Rarity") ? text : l)))).map((s) => s.key);
    expect(keys("Monster Rarity: +50%")).not.toContain("monsterRarity");
    expect(keys("Monster Rarity:")).not.toContain("monsterRarity");
    expect(keys("Monster Raritv: +60%")).toContain("monsterRarity");
  });

  it("colours no other item's lines", () => {
    expect(colours(read(TOP, "Solar Amulet"), stats)).toEqual([]);
  });

  it("knows the names in the game's other languages", () => {
    expect(knownStats(read(["Редкость предметов: +25%"]), "ru")).toMatchObject([{ key: "itemRarity", value: 25 }]);
    expect(knownStats(read(["몬스터 희귀도: +60%"]), "ko")).toMatchObject([{ key: "monsterRarity", value: 60 }]);
    expect(knownStats(read(["怪物效能：+16%"]), "zh-Hant")).toMatchObject([{ key: "effectiveness", value: 16 }]);
  });
});
