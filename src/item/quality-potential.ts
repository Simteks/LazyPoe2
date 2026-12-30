// What grows with quality, and where it ends up at 20%, Exile UI style. Ordinary quality raises an
// armour's own Armour, Evasion and Energy Shield and a weapon's physical damage; catalyst quality
// on a ring, amulet or jewel raises the modifiers carrying its tag (life, fire, attack, speed…).
import type { ParsedItem } from "./parser";
import { weaponDps } from "./weapon";

export interface PotentialRow { label: string; now: number; max: number; line?: string; lineMax?: string }
export interface PotentialGroup { title: string; rows: PotentialRow[] }

const CATALYSTS: [tag: string, name: string][] = [
  ["life", "Flesh"], ["mana", "Neural"], ["defences", "Carapace"], ["physical", "Uul-Netol's"],
  ["fire", "Xoph's"], ["cold", "Tul's"], ["lightning", "Esh's"], ["chaos", "Chayula's"],
  ["attack", "Reaver"], ["caster", "Sibilant"], ["speed", "Skittering"], ["attribute", "Adaptive"], ["minion", "Necrotic"],
];

/** The item's catalyst quality type as a tag ("Fire Modifiers" → "fire"), English only. */
export function catalystTag(type: string | undefined): string | undefined {
  if (!type) return undefined;
  const raw = type.toLowerCase().replace(/ modifiers?$/, "").replace(/^attributes$/, "attribute").replace(/^defence$/, "defences");
  return CATALYSTS.some(([t]) => t === raw) ? raw : undefined;
}

const firstNumber = (line: string) => Number(/(\d+(?:\.\d+)?)/.exec(line)?.[1] ?? NaN);
function scaleLine(line: string, factor: number): string {
  return line.replace(/\d+(?:\.\d+)?/g, (n) => {
    const v = Number(n) * factor;
    return n.includes(".") ? v.toFixed(n.split(".")[1].length) : String(Math.round(v));
  });
}

export function qualityPotential(item: ParsedItem): PotentialGroup[] {
  if (item.corrupted || item.mirrored || item.sanctified) return [];
  const quality = item.quality ?? 0;
  const groups: PotentialGroup[] = [];
  const catalysable = /\b(ring|amulet|jewel)s?\b/i.test(item.itemClass);

  if (!item.qualityType && !catalysable) {
    // Already at 20% or more: nothing left to grow.
    if (quality >= 20) return groups;
    const f = quality >= 20 ? 1 : 120 / (100 + quality);
    const rows: PotentialRow[] = [];
    const d = item.defences ?? {};
    if (d.armour) rows.push({ label: "Armour", now: d.armour, max: Math.round(d.armour * f) });
    if (d.evasion) rows.push({ label: "Evasion", now: d.evasion, max: Math.round(d.evasion * f) });
    if (d.energyShield) rows.push({ label: "Energy Shield", now: d.energyShield, max: Math.round(d.energyShield * f) });
    const w = weaponDps(item);
    if (w?.physical) {
      const max = w.physicalAtQ20 ?? w.physical;
      rows.push({ label: "Physical DPS", now: Math.round(w.physical), max: Math.round(quality >= 20 ? w.physical : max) });
      rows.push({ label: "Total DPS", now: Math.round(w.total), max: Math.round(w.total - w.physical + (quality >= 20 ? w.physical : max)) });
    }
    if (rows.length) groups.push({ title: `Quality ${quality}% → 20%`, rows });
    return groups;
  }

  if (!catalysable) return groups;
  const current = catalystTag(item.qualityType);
  // Catalyst quality works on the explicit modifiers, not the implicit.
  const mods = item.mods.filter((m) => m.kind !== "implicit");
  for (const [tag, name] of CATALYSTS) {
    const q = current === tag ? quality : 0;
    if (q >= 20 && current === tag) continue;
    const factor = 120 / (100 + q);
    const rows: PotentialRow[] = [];
    for (const m of mods) {
      if (!m.tags.some((t) => t.toLowerCase() === tag)) continue;
      for (const line of m.lines) {
        const now = firstNumber(line);
        if (!Number.isFinite(now) || now === 0) continue;
        const lineMax = scaleLine(line, factor);
        rows.push({ label: line, now, max: firstNumber(lineMax), line, lineMax });
      }
    }
    if (rows.length) groups.push({ title: current === tag ? `${name} catalyst, ${q}% → 20%` : `With ${name} catalysts (20%)`, rows });
  }
  // The type it already has comes first.
  return groups.sort((a, b) => Number(b.title.includes("→")) - Number(a.title.includes("→")));
}
