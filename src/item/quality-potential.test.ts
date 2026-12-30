import { describe, expect, it } from "vitest";
import rareGloves from "./fixtures/rare-gloves.txt?raw";
import magicSword from "./fixtures/magic-sword.txt?raw";
import { parseItem } from "./parser";
import { qualityPotential } from "./quality-potential";

const ring = (quality: string) => `Item Class: Rings
Rarity: Rare
Storm Loop
Ruby Ring
--------
${quality}Requires: Level 40
--------
Item Level: 70
--------
{ Implicit Modifier — Elemental, Fire, Resistance }
+25% to Fire Resistance (implicit)
--------
{ Prefix Modifier "Hale" (Tier: 5) — Life }
+80(70-84) to maximum Life
{ Suffix Modifier "of the Salamander" (Tier: 4) — Elemental, Fire, Resistance }
+30(26-30)% to Fire Resistance
{ Suffix Modifier "of Skill" (Tier: 3) — Attack, Speed }
8(7-9)% increased Attack Speed
`;

describe("quality potential", () => {
  it("armour: defences at 20% quality", () => {
    const item = parseItem(rareGloves)!;
    expect(qualityPotential(item)).toEqual([]); // already at 20%
    const at10 = { ...item, quality: 10, defences: { evasion: 110 } };
    expect(qualityPotential(at10)[0].rows[0]).toMatchObject({ now: 110, max: 120 });
  });
  it("weapon: physical DPS at 20%", () => {
    const item = parseItem(magicSword)!;
    const groups = qualityPotential(item);
    expect(groups[0]?.rows.some((r) => r.label === "Physical DPS")).toBe(true);
  });
  it("ring without quality: what each catalyst would raise, explicit mods only", () => {
    const groups = qualityPotential(parseItem(ring(""))!);
    const fire = groups.find((g) => g.title.includes("Xoph"))!;
    expect(fire.rows.map((r) => r.lineMax)).toEqual(["+36(31-36)% to Fire Resistance"]);
    expect(groups.find((g) => g.title.includes("Flesh"))!.rows[0]).toMatchObject({ now: 80, max: 96 });
    expect(groups.find((g) => g.title.includes("Skittering"))!.rows[0]).toMatchObject({ now: 8, max: 10 });
  });
  it("ring with fire catalyst quality: from its quality to 20%, listed first", () => {
    const groups = qualityPotential(parseItem(ring("Quality (Fire Modifiers): +10% (augmented)\n"))!);
    expect(groups[0].title).toBe("Xoph's catalyst, 10% → 20%");
    expect(groups[0].rows[0]).toMatchObject({ now: 30, max: 33 });
  });
});
