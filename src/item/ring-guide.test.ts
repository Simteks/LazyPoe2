import { describe, expect, it } from "vitest";
import modData from "../data/mod-data.json";
import type { SimulatedMod } from "./craft-catalogue";
import { goalChoices, wantedFamily, type WantedMod } from "./craft-method-goal";
import { parseItem, type ParsedItem } from "./parser";
import type { ModData } from "./possible-mods";
import { isRing, ringAdvice, ringBlocked, ringCase, ringGoalProblems, type RingCase, type RingGoal } from "./ring-guide";
import { movesTo, OK, reached, readKey, solveRing, stateKey, UNWANTED_PREFIX, WRONG, type RingProblem, type RingState } from "./ring-guide-solver";

const data = modData as unknown as ModData;
const ring = parseItem(`Item Class: Rings
Rarity: Normal
Sapphire Ring
--------
Item Level: 82`)!;
const choices = goalChoices(ring, data)!;
function mod(kind: "prefix" | "suffix", type: string, tier = 1, qualifier?: string): SimulatedMod {
  const found = wantedFamily({ kind, type }, choices)!.allTiers.find((x) => x.tier === tier)!;
  return { kind, name: found.name, tier, tags: [], lines: found.text.split("\n"), qualifier };
}
const rare = (...mods: SimulatedMod[]): ParsedItem => ({ ...ring, rarity: "Rare", isAdvancedCopy: true, mods });
const magic = (...mods: SimulatedMod[]): ParsedItem => ({ ...rare(...mods), rarity: "Magic" });
const life = (tier: number): WantedMod => ({ kind: "prefix", type: "IncreasedLife", tier });
const fire = (tier: number): WantedMod => ({ kind: "suffix", type: "FireResistance", tier });
const cold = (tier: number): WantedMod => ({ kind: "suffix", type: "ColdResistance", tier });

/** In Exalted Orbs, close to those of December 30, 2026. */
const PRICES: Record<string, number> = {
  "Orb of Transmutation": 0.12, "Greater Orb of Transmutation": 0.18, "Perfect Orb of Transmutation": 14.5, "Orb of Augmentation": 0.27, "Greater Orb of Augmentation": 0.45, "Perfect Orb of Augmentation": 59.5,
  "Regal Orb": 0.78, "Greater Regal Orb": 2.5, "Perfect Regal Orb": 22, "Exalted Orb": 1, "Greater Exalted Orb": 4.5, "Perfect Exalted Orb": 954, "Chaos Orb": 26.6, "Greater Chaos Orb": 77.6, "Perfect Chaos Orb": 1465,
  "Orb of Annulment": 186, "Fracturing Orb": 1344, "Omen of Sinistral Exaltation": 21.8, "Omen of Dextral Exaltation": 9.6, "Omen of Greater Exaltation": 5, "Omen of Sinistral Annulment": 3553, "Omen of Dextral Annulment": 3202,
  "Omen of Sinistral Erasure": 2986, "Omen of Dextral Erasure": 2727, "Essence of the Body": 9.5, "Greater Essence of Insulation": 0.9,
};
const caseOf = (item: ParsedItem, goal: RingGoal, spare?: number, prices: Record<string, number> | undefined = PRICES) => ringCase(item, goal, data, prices, spare);
function solved(item: ParsedItem, goal: RingGoal, spare?: number, prices = PRICES) {
  const asked = caseOf(item, goal, spare, prices) as RingCase;
  expect(asked).not.toHaveProperty("why");
  const solution = solveRing(asked.problem);
  expect(solution.exact).toBe(true);
  return { asked, solution, advice: ringAdvice(asked, solution.table, item, goal, data)! };
}
const said = (item: ParsedItem, goal: RingGoal, spare?: number, prices?: Record<string, number>) => {
  const asked = caseOf(item, goal, spare, prices);
  return "why" in asked ? asked.why.map((w) => w.text).join(" ") : "";
};

describe("what the ring guide refuses, without any figure", () => {
  it("is for rings only", () => {
    expect(isRing(ring, data)).toBe(true);
    expect(isRing({ ...ring, itemClass: "Amulets", baseType: "Gold Amulet" }, data)).toBe(false);
  });
  it.each([
    ["corrupted", { corrupted: true }, /Corrupted/], ["mirrored", { mirrored: true }, /Mirrored/], ["sanctified", { sanctified: true }, /Sanctified/],
    ["unique", { rarity: "Unique" }, /Normal, Magic or Rare/], ["unidentified", { rarity: "Rare", unidentified: true }, /unidentified/], ["without a level", { itemLevel: undefined }, /item level/],
  ] as const)("a ring %s", (_, changes, why) => {
    expect(ringBlocked({ ...ring, ...changes } as ParsedItem, data)!.text).toMatch(why);
    expect(said({ ...ring, ...changes } as ParsedItem, [life(3)])).toMatch(why);
  });
  it("no goal, the same modifier twice, too many on a side, an item level too low, a weight not known", () => {
    expect(said(ring, [])).toMatch(/Choose at least one/);
    expect(said(ring, [life(3), life(1)])).toMatch(/Already chosen/);
    expect(said(ring, [fire(3), cold(3), { kind: "suffix", type: "LightningResistance", tier: 3 }, { kind: "suffix", type: "ChaosResistance", tier: 3 }])).toMatch(/Suffixes full/);
    expect(said({ ...ring, itemLevel: 40 }, [fire(1)])).toMatch(/Needs item level/);
    expect(said(ring, [{ kind: "suffix", type: "IncreasedCastSpeed", tier: 1 }])).toMatch(/chances aren't known/);
    expect(ringGoalProblems([life(3), fire(3)], ring, data)).toEqual([]);
  });
  it("prices not loaded", () => {
    const none = ringCase(ring, [life(3)], data, undefined);
    expect("why" in none && none.why[0]!.text).toMatch(/No prices yet/);
  });
  it("a modifier it can't read", () => {
    expect(said(rare({ ...mod("prefix", "IncreasedMana"), name: "Unheard of", lines: ["Something new"], tier: undefined }), [life(3)])).toMatch(/can't read/);
  });
});

describe("a missing price", () => {
  it("leaves its orb out and says so, never counting it as free", () => {
    const { ["Essence of the Body"]: _, ["Greater Orb of Augmentation"]: __, ...some } = PRICES;
    const { asked, solution } = solved(ring, [life(3)], 5, some);
    expect(asked.unpriced).toContain("Greater Orb of Augmentation");
    expect(asked.problem.moves.some((m) => m.method === "Greater Orb of Augmentation")).toBe(false);
    expect(solution.table.cost.every((c) => c >= 0)).toBe(true);
  });
  it("gives no figure when nothing leads to the goal any more", () => {
    const { advice } = solved(ring, [life(3)], undefined, { "Regal Orb": 1 });
    expect(advice).toMatchObject({ state: "stuck", others: [] });
    expect(advice.cost).toBeUndefined();
    expect(advice.chance).toBeUndefined();
  });
});

describe("the advice", () => {
  it("starts from a Normal ring, and the cost grows with the goal", () => {
    const easy = solved(ring, [life(3)], 5).advice, both = solved(ring, [life(3), fire(3)], 5).advice, best = solved(ring, [life(1), fire(1)], 5).advice;
    expect(easy.action!.method).toMatch(/Transmutation$/);
    expect(easy.cost!).toBeLessThan(both.cost!);
    expect(both.cost!).toBeLessThan(best.cost!);
  });
  it("stops once the goal is reached, whatever else is on the ring", () => {
    expect(solved(rare(mod("prefix", "IncreasedLife", 2), mod("suffix", "FireResistance", 3), mod("suffix", "Strength")), [life(3), fire(3)], 5).advice.state).toBe("done");
    // The wanted family at too low a tier isn't the goal.
    expect(solved(rare(mod("prefix", "IncreasedLife", 5)), [life(3)], 5).advice.state).not.toBe("done");
  });
  it("starts again only at a price given, and never without one", () => {
    const bad = rare(mod("prefix", "IncreasedMana"), mod("prefix", "EvasionRating"), mod("prefix", "PhysicalDamage"), mod("suffix", "Strength"), mod("suffix", "Dexterity"), mod("suffix", "Intelligence"));
    expect(solved(bad, [life(1), fire(1)], 5).advice).toMatchObject({ state: "restart" });
    const alone = solved(bad, [life(1), fire(1)]);
    expect(alone.advice.state).toBe("guide");
    expect(alone.asked.problem.moves.some((m) => m.kind === "restart")).toBe(false);
  });
  it("keeps its risk and its chance within what the ring allows", () => {
    const item = rare(mod("prefix", "IncreasedLife"), mod("suffix", "Strength"), mod("suffix", "Dexterity"), mod("suffix", "Intelligence"));
    const { advice } = solved(item, [life(3), fire(3)]);
    expect(advice.chance!).toBeGreaterThan(0);
    expect(advice.chance!).toBeLessThanOrEqual(1);
    expect(advice.then.reduce((sum, x) => sum + x.share, 0)).toBeCloseTo(1, 6);
    if (advice.action!.risk) expect(advice.action!.risk).toMatchObject({ slots: [0], of: 4 });
  });
  it("a Fractured modifier in the way: another ring, or no way at all", () => {
    const wrong = rare(mod("prefix", "IncreasedLife", 6, "Fractured"), mod("suffix", "Strength"));
    expect(solved(wrong, [life(1)], 5).advice.state).toBe("restart");
    const alone = solved(wrong, [life(1)]).advice;
    expect(alone.state).toBe("stuck");
    expect(alone.cost).toBeUndefined();
  });
  it("never fractures a ring with a Desecrated modifier", () => {
    const item = rare(mod("prefix", "IncreasedLife"), mod("prefix", "IncreasedMana"), mod("suffix", "Strength"), mod("suffix", "Dexterity", 1, "Desecrated"));
    expect((caseOf(item, [life(1), fire(1)]) as RingCase).problem.moves.some((m) => m.kind === "fracture")).toBe(false);
  });
  it("one calculation serves every copy of the same craft", () => {
    const goal = [life(3), fire(3)];
    const { asked, solution } = solved(ring, goal, 5);
    const next = magic(mod("prefix", "IncreasedLife", 2));
    const again = caseOf(next, goal, 5) as RingCase;
    expect(again.key).toBe(asked.key);
    expect(ringAdvice(again, solution.table, next, goal, data)!.cost).toBeCloseTo(solved(next, goal, 5).advice.cost!, 3);
  });
});

describe("the calculation", () => {
  it("one orb, one chance in four, thrown again on a new ring: the average worked out by hand", () => {
    // 1 for the orb; wanted 1 time in 4, else 3 more for another ring; then 2 to make it Rare, which adds a suffix.
    const problem: RingProblem = {
      wanted: [{ side: 0, ok: [1], low: [0] }],
      others: [{ all: [3], one: [0] }, { all: [0], one: [0] }],
      moves: [
        { kind: "add", from: 0, method: "a", omens: [], cost: 1, level: 0 },
        { kind: "regal", from: 1, method: "r", omens: [], cost: 200, level: 0 },
        { kind: "restart", from: 2, method: "", omens: [], cost: 3 },
      ],
      start: { rarity: 0, has: [0], others: [0, 0], fractured: 0 },
    };
    const { table, exact } = solveRing(problem);
    expect(exact).toBe(true);
    // Four orbs and three rings on average, then the Regal: 4 + 9 + 200.
    expect(table.cost[table.keys.indexOf(stateKey(problem.start))]).toBeCloseTo(213, 4);
  });

  it.each([[5], [undefined]])("agrees with a plain repetition, another ring at %s", (spare) => {
    const { asked: { problem }, solution: { table } } = solved(ring, [life(3), fire(3)], spare);
    const at = new Map([...table.keys].map((key, i) => [key, i]));
    // The cost of the best move from each state is the state's cost: nothing cheaper is left.
    for (const [key, i] of at) {
      const s = readKey(key, 2);
      expect(stateKey(s)).toBe(key);
      if (reached(s)) { expect(table.cost[i]).toBe(0); continue; }
      let best = Infinity;
      for (const m of problem.moves) {
        const odds = movesTo(problem, s, m);
        if (!odds) continue;
        expect([...odds.values()].reduce((a, b) => a + b, 0)).toBeCloseTo(1, 9);
        best = Math.min(best, m.cost + [...odds].reduce((sum, [to, p]) => sum + p * table.cost[at.get(to)!]!, 0));
      }
      if (Number.isFinite(best)) expect(Math.abs(best / table.cost[i]! - 1)).toBeLessThan(1e-4);
      else expect(table.cost[i]).toBe(Infinity);
    }
  });

  it("never removes a Fractured modifier, nor goes on from one at too low a tier", () => {
    const { problem } = caseOf(ring, [life(3), fire(3)]) as RingCase;
    const annul = problem.moves.find((m) => m.kind === "annul" && m.from === 2 && m.side === undefined)!;
    const state: RingState = { rarity: 2, has: [OK, 0], others: [1, 0], fractured: 1 };
    expect([...movesTo(problem, state, annul)!.keys()].map((k) => readKey(k, 2))).toEqual([{ ...state, others: [0, 0] }]);
    expect(movesTo(problem, { ...state, has: [0, 0], fractured: UNWANTED_PREFIX }, annul)).toBeUndefined();
    for (const m of problem.moves) expect(movesTo(problem, { ...state, has: [2, 0], fractured: WRONG }, m)).toBeUndefined();
  });
});
