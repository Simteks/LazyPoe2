// What a waystone shows at its top (item rarity, pack size, drop chance…), ranked by the user's limits.

import type { WaystoneStats } from "../settings";
import { WAYSTONE_STATS } from "./game-words";

/** Each stat, in the game's order: its name in the options, and the trade site's filter that WAYSTONE_STATS knows it by. */
export const STATS = [
  { key: "itemRarity", name: "Item Rarity", filter: "map_iir" },
  { key: "packSize", name: "Pack Size", filter: "map_packsize" },
  { key: "monsterRarity", name: "Monster Rarity", filter: "map_rare_monsters" },
  { key: "effectiveness", name: "Monster Effectiveness", filter: "map_magic_monsters" },
  { key: "dropChance", name: "Waystone Drop Chance", filter: "map_bonus" },
] as const;
export type WaystoneStat = (typeof STATS)[number]["key"];
export type StatRank = "good" | "best";

/** Each name the game gives a stat, in every language. */
export const STAT_NAMES: { name: string; key: WaystoneStat }[] = [...WAYSTONE_STATS].flatMap(([name, filter]) => {
  const stat = STATS.find((s) => s.filter === filter);
  return stat ? [{ name, key: stat.key }] : [];
});

/** The rank of a stat with this value; undefined: under the limits, or never coloured. */
export function statRank(key: WaystoneStat, value: number, stats: WaystoneStats): StatRank | undefined {
  const { good, best } = stats[key];
  return best && value >= best ? "best" : good && value >= good ? "good" : undefined;
}

/** The same for a line of the map check's summary: "Item Rarity", "+34%". */
export function summaryRank({ label, value }: { label: string; value: string }, stats: WaystoneStats | undefined): StatRank | undefined {
  const key = STAT_NAMES.find((s) => s.name === label)?.key;
  return stats && key && statRank(key, Number.parseInt(value, 10), stats);
}
