// The ring guide of Advanced Crafting (experimental): from the ring as copied and the modifiers
// wanted, the orb with the lowest average cost left until the goal, its chance and what follows. It
// only advises. Here: the ring, the goal, the game's rules, weights and prices, and what is said; the
// calculation is in ring-guide-solver.ts. What isn't known for sure is left out, and said in the help.

import { familiesClash } from "./craft-catalogue";
import {
  acceptedTiers, GOAL_SLOTS, goalMemory, goalRules, itemBlocked, readMods, said, slotProblem, UNREAD, withEssenceMods,
  type GoalRules, type GoalSlot, type MethodGoal, type Said, type SlotProblem, type WantedMod,
} from "./craft-method-goal";
import { ANNUL, graded, sideOmen, type PlanAction } from "./craft-method";
import { currencyById, LEGACY_OMENS, minModLevel, type CurrencyId, type Grade } from "./currency";
import { isDesecrated, isFractured, isUnrevealed, maxAffixes, type ParsedItem } from "./parser";
import { findBaseName, possibleMods, type AffixKind, type ModData, type ModFamily } from "./possible-mods";
import {
  ABSENT, LOW, movesTo, OK, reached, readKey, stateKey, UNWANTED_PREFIX, UNWANTED_SUFFIX, WRONG,
  type LevelIndex, type RingMove, type RingProblem, type RingState, type RingTable, type Side,
} from "./ring-guide-solver";

/** Marks the texts shown through t(): i18n-sources.test.ts reads them. */
const say = (text: string) => text;

export type RingGoal = WantedMod[];
export const RING_GOAL_MAX = 6;
export const { keep: keepRingGoal, of: ringGoalOf } = goalMemory<{ wanted: RingGoal; /** Price of another ring, in Exalted Orbs. */ spare?: number }>();

export const isRing = (item: ParsedItem, data: ModData) => data.bases[findBaseName(item, data) ?? ""]?.itemClass === "Ring";
/** Why no plan can be made for this ring, whatever is wanted. */
export function ringBlocked(item: ParsedItem, data: ModData): Said | undefined {
  const blocked = itemBlocked(item, data);
  if (blocked) return blocked;
  if (!["Normal", "Magic", "Rare"].includes(item.rarity)) return said(say("This guide needs a Normal, Magic or Rare ring."));
  if (item.itemLevel === undefined) return said(say("The copy doesn't say the item level: the chances depend on it."));
  if (item.mods.some(isUnrevealed)) return said(say("Reveal the Desecrated modifier at the Well of Souls first, then copy the ring again."));
  const rare = { ...item, rarity: "Rare" };
  if (maxAffixes(rare, "prefix") !== 3 || maxAffixes(rare, "suffix") !== 3) return said(say("This ring can't have the usual 3 prefixes and 3 suffixes: the guide can't count its chances yet."));
  return undefined;
}

// --- The goal ------------------------------------------------------------------------------------

const asSlots = (goal: RingGoal): MethodGoal => Object.fromEntries(goal.map((w, i) => [GOAL_SLOTS[i]!, w]));
/** Why a modifier can't be wanted at this rank, beside the others. */
export function ringSlotProblem(goal: RingGoal, rank: number, wanted: WantedMod, rules: GoalRules): SlotProblem | undefined {
  const family = (wanted.kind === "prefix" ? rules.choices.usual.prefixes : rules.choices.usual.suffixes).find((f) => f.type === wanted.type);
  if (!family) return said(say("Not on this base"));
  const tiers = acceptedTiers(wanted, family, rules.item);
  if (tiers.length && tiers.some((x) => x.weight === undefined)) return said(say("Its chances aren't known"));
  const others = goal.map((w, i) => (i === rank ? undefined : w));
  if (others.some((o) => o?.kind === wanted.kind && o.type === wanted.type)) return said(say("Already chosen"));
  if (others.some((o) => o && familiesClash(o.type, wanted.type, rules.data))) return said(say("Can't be with another one chosen"));
  return slotProblem(asSlots(goal), GOAL_SLOTS[rank] as GoalSlot, wanted, rules);
}
export function ringGoalProblems(goal: RingGoal, item: ParsedItem, data: ModData): (SlotProblem & { rank?: number })[] {
  const blocked = ringBlocked(item, data);
  const rules = goalRules(item, data);
  if (blocked || !rules) return [blocked ?? said(say("This guide needs a Normal, Magic or Rare ring."))];
  if (!goal.length) return [said(say("Choose at least one modifier."))];
  return goal.flatMap((w, rank) => { const p = ringSlotProblem(goal, rank, w, rules); return p ? [{ ...p, rank }] : []; });
}

// --- The ring as the calculation sees it ----------------------------------------------------------

/** The levels of LevelIndex: no minimum, Greater then Perfect orbs, for a Rare then for a Magic item. */
const LEVELS: [CurrencyId, Grade][] = [["exalted", "normal"], ["exalted", "greater"], ["exalted", "perfect"], ["aug", "greater"], ["aug", "perfect"]];
const levels = () => LEVELS.map(([id, grade]) => minModLevel(currencyById(id), grade));
const sideOf = (kind: AffixKind): Side => (kind === "prefix" ? 0 : 1);
const weightAt = (family: ModFamily, min: number, keep: (tier: number) => boolean = () => true) =>
  family.tiers.reduce((sum, x) => sum + (x.level >= min && keep(x.tier) ? x.weight ?? 0 : 0), 0);

export interface RingRead {
  state: RingState;
  /** Index in item.mods of each wanted modifier the ring has, at a tier accepted. */
  got: (number | undefined)[];
  /** The families of the other modifiers. */
  others: { side: Side; family?: string }[];
}
/** The ring's state; undefined when a modifier that could be a wanted one can't be read. */
export function readRing(copied: ParsedItem, goal: RingGoal, rules: GoalRules): RingRead | { unread: number } {
  const item = withEssenceMods(copied, rules.data);
  const mods = readMods(item, rules.data, rules.choices);
  const has = goal.map(() => ABSENT), got: RingRead["got"] = goal.map(() => undefined), others: RingRead["others"] = [];
  let fractured = 0, unread = 0;
  for (const m of mods) {
    const rank = goal.findIndex((w) => w.kind === m.kind && w.type === m.family);
    const held = isFractured(item.mods[m.index]!);
    if (rank >= 0 && m.tier === undefined) { unread++; continue; }
    if (rank < 0) {
      if (!m.family) unread++;
      others.push({ side: sideOf(m.kind), family: m.family });
      if (held) fractured = m.kind === "prefix" ? UNWANTED_PREFIX : UNWANTED_SUFFIX;
      continue;
    }
    const ok = m.tier! <= goal[rank]!.tier;
    has[rank] = ok ? OK : LOW;
    if (ok) got[rank] = m.index;
    if (held) fractured = ok ? rank + 1 : WRONG;
  }
  if (unread) return { unread };
  const rarity = (["Normal", "Magic", "Rare"].indexOf(item.rarity)) as RingState["rarity"];
  return { state: { rarity, has, others: [others.filter((o) => !o.side).length, others.filter((o) => o.side).length], fractured }, got, others };
}

/** The orbs and omens the plan can use, priced. The names without a price are left out, and said. */
function ringMoves(goal: RingGoal, families: ModFamily[], item: ParsedItem, data: ModData, values: Record<string, number>, spare?: number): { moves: RingMove[]; unpriced: string[] } {
  const moves: RingMove[] = [], unpriced = new Set<string>();
  const move = (m: Omit<RingMove, "cost" | "omens"> & { omens?: string[] }) => {
    const omens = m.omens ?? [];
    if (omens.some((o) => LEGACY_OMENS.has(o) || !data.omens[o])) return;
    const none = [m.method, ...omens].filter((name) => !(values[name]! > 0) || !Number.isFinite(values[name]));
    none.forEach((name) => unpriced.add(name));
    if (!none.length) moves.push({ ...m, omens, cost: [m.method, ...omens].reduce((sum, name) => sum + values[name]!, 0) });
  };
  const kinds: AffixKind[] = ["prefix", "suffix"];
  /** Each grade of an orb, with the level index of the grade. */
  const grades = (name: string, at: [LevelIndex, LevelIndex, LevelIndex], each: (method: string, level: LevelIndex) => void) =>
    graded(name).reverse().forEach((method, i) => each(method, at[i]!));
  grades("Orb of Transmutation", [0, 3, 4], (method, level) => move({ kind: "add", from: 0, method, level }));
  grades("Orb of Augmentation", [0, 3, 4], (method, level) => move({ kind: "add", from: 1, method, level }));
  grades("Regal Orb", [0, 1, 2], (method, level) => move({ kind: "regal", from: 1, method, level }));
  move({ kind: "annul", from: 1, method: ANNUL });
  for (const e of data.essences) {
    if ((e.category ?? "essence") !== "essence" || !["lesser", "normal", "greater"].includes(e.tier)) continue;
    for (const x of e.targets) {
      const gives = x.classes.includes("Ring") && !x.bases ? goal.findIndex((w) => w.kind === x.kind && w.type === x.type) : -1;
      const tier = families.find((f) => f.kind === x.kind && f.type === x.type)?.tiers.find((y) => y.text === x.text)?.tier;
      if (gives >= 0 && tier !== undefined && tier <= goal[gives]!.tier) move({ kind: "essence", from: 1, method: e.name, gives });
    }
  }
  grades("Exalted Orb", [0, 1, 2], (method, level) => {
    move({ kind: "add", from: 2, method, level });
    for (const kind of kinds) move({ kind: "add", from: 2, method, level, side: sideOf(kind), omens: [sideOmen(kind, "Exaltation")] });
    move({ kind: "add", from: 2, method, level, count: 2, omens: ["Omen of Greater Exaltation"] });
  });
  grades("Chaos Orb", [0, 1, 2], (method, level) => {
    move({ kind: "chaos", from: 2, method, level });
    for (const kind of kinds) move({ kind: "chaos", from: 2, method, level, side: sideOf(kind), omens: [sideOmen(kind, "Erasure")] });
  });
  move({ kind: "annul", from: 2, method: ANNUL });
  for (const kind of kinds) move({ kind: "annul", from: 2, method: ANNUL, side: sideOf(kind), omens: [sideOmen(kind, "Annulment")] });
  // A Desecrated modifier can't be Fractured, and the calculation doesn't follow which one it is.
  if (!item.mods.some(isDesecrated)) move({ kind: "fracture", from: 2, method: "Fracturing Orb" });
  if (spare !== undefined && spare > 0 && Number.isFinite(spare)) moves.push({ kind: "restart", from: 2, method: "", omens: [], cost: spare });
  return { moves, unpriced: [...unpriced] };
}

export interface RingCase {
  problem: RingProblem;
  read: RingRead;
  /** Same for every copy of the same craft: the calculation done once serves them all. */
  key: string;
  unpriced: string[];
  /** A modifier of unknown weight can be added: the chances leave it out. */
  incomplete: boolean;
}
/** Everything the calculation needs; or why there is none. `spare`: price of another ring, as `values`. */
export function ringCase(item: ParsedItem, goal: RingGoal, data: ModData, values: Record<string, number> | undefined, spare?: number): RingCase | { why: Said[] } {
  // A Fractured modifier in the way is the plan's business: it says whether another ring is needed.
  const problems = ringGoalProblems(goal, item, data).filter((p) => !p.fixed);
  if (problems.length) return { why: problems };
  if (!values) return { why: [said(say("No prices yet: the guide needs them to compare the orbs. Turn them on in the options, or wait until they have loaded."))] };
  const rules = goalRules(item, data)!;
  const read = readRing(item, goal, rules);
  if ("unread" in read) return { why: [said(UNREAD, { n: read.unread }), said(say("One of them could be a modifier you want: no advice is given."))] };
  const pool = possibleMods({ ...item, mods: [] }, data)!;
  const families = [...pool.prefixes, ...pool.suffixes];
  const min = levels();
  const wantedOf = (f: ModFamily) => goal.find((w) => w.kind === f.kind && w.type === f.type);
  const free = families.filter((f) => !wantedOf(f));
  const wanted = goal.map((w) => {
    const family = families.find((f) => f.kind === w.kind && f.type === w.type);
    const at = (keep: (tier: number) => boolean) => min.map((m) => (family ? weightAt(family, m, keep) : 0));
    return { side: sideOf(w.kind), ok: at((x) => x <= w.tier), low: at((x) => x > w.tier) };
  });
  const others = (["prefix", "suffix"] as const).map((kind) => {
    const list = free.filter((f) => f.kind === kind);
    const whole = list.reduce((sum, f) => sum + weightAt(f, 0), 0);
    return {
      all: min.map((m) => list.reduce((sum, f) => sum + weightAt(f, m), 0)),
      // The heavier a family, the more often it is one of those on the ring.
      one: min.map((m) => (whole ? list.reduce((sum, f) => sum + weightAt(f, 0) * weightAt(f, m), 0) / whole : 0)),
    };
  }) as RingProblem["others"];
  const { moves, unpriced } = ringMoves(goal, families, item, data, values, spare);
  const problem: RingProblem = { wanted, others, moves, start: read.state };
  return { problem, read, key: JSON.stringify([wanted, others, moves]), unpriced, incomplete: families.some((f) => f.tiers.some((x) => x.weight === undefined)) };
}

// --- The advice ----------------------------------------------------------------------------------

export interface RingAdvice {
  state: "guide" | "done" | "restart" | "stuck";
  action?: PlanAction<number>;
  others: PlanAction<number>[];
  /** What the chance is about, and the chance. */
  hope?: Said;
  chance?: number;
  /** Average cost left, this orb included, as the prices given. Undefined: no figure. */
  cost?: number;
  why: Said[];
  /** When it fails: the next moves, most likely first, and how often each. */
  then: { move: RingMove; share: number; same: boolean }[];
}
const HOPES: Record<RingMove["kind"], string> = {
  add: say("Chance of a modifier you want:"),
  regal: say("Chance of a modifier you want:"),
  essence: say("Chance of a modifier you want:"),
  chaos: say("Chance of one more modifier you want, without losing one:"),
  annul: say("Chance that it only removes what you don't want:"),
  fracture: say("Chance to lock a modifier you want:"),
  restart: "",
};
const REASONS: Record<RingMove["kind"], string> = {
  add: say("Among everything this ring can still get, this is the cheapest way on average to go on from here."),
  regal: say("The ring has to be Rare to hold more modifiers, and this costs less on average than improving it further as Magic."),
  essence: say("This Essence guarantees a modifier you want and makes the ring Rare."),
  chaos: say("It removes one modifier at random and adds another: here, that costs less on average than an Orb of Annulment then an Exalted Orb."),
  annul: say("A modifier you don't want takes a place or keeps a better one out: it has to go."),
  fracture: say("A Fractured modifier can't be removed any more: what follows no longer puts it at risk, which is worth its price here."),
  restart: say("With the price you gave for another ring, going on with this one would cost more on average."),
};

/** The advice for a ring, once its case is solved. Undefined: this ring isn't in the solution. */
export function ringAdvice({ problem, read }: RingCase, table: RingTable, item: ParsedItem, goal: RingGoal, data: ModData): RingAdvice | undefined {
  const { state } = read;
  if (reached(state)) return { state: "done", others: [], then: [], why: [said(say("Every modifier you wanted is on the ring. The guide stops here."))] };
  const at = indexOf(table);
  const id = at.get(stateKey(state));
  if (id === undefined) return undefined;
  const move = problem.moves[table.move[id]!];
  const cost = table.cost[id]!;
  if (!move || !Number.isFinite(cost)) {
    const why = [said(say("With the orbs that have a price, nothing surely leads from this ring to your goal."))];
    if (state.fractured >= UNWANTED_PREFIX) why.push(said(say("Its Fractured modifier can't be removed, and it takes a place you need.")));
    if (!problem.moves.some((m) => m.kind === "restart")) why.push(said(say("Give the price of another ring to let the guide start again.")));
    return { state: "stuck", others: [], then: [], why };
  }
  if (move.kind === "restart") return { state: "restart", others: [], then: [], cost, why: [said(REASONS.restart)] };

  // The chances of this very ring: its other modifiers are known here.
  const rules = goalRules(item, data)!;
  const pool = possibleMods({ ...item, mods: [] }, data)!;
  const here: RingProblem = { ...problem, others: problem.others.map((o, side) => {
    const free = (side ? pool.suffixes : pool.prefixes).filter((f) => !goal.some((w) => w.kind === f.kind && w.type === f.type) && !read.others.some((x) => x.side === side && x.family === f.type));
    return { one: o.one, all: levels().map((m, i) => free.reduce((sum, f) => sum + weightAt(f, m), 0) + state.others[side]! * o.one[i]!) };
  }) as RingProblem["others"] };
  const count = (s: RingState) => s.has.filter((h) => h === OK).length;
  let chance = 0, loss = 0;
  const next = new Map<number, number>();
  for (const [key, p] of movesTo(here, state, move) ?? []) {
    const after = readKey(key, goal.length);
    const lost = after.has.some((h, i) => state.has[i] === OK && h !== OK);
    if (lost) loss += p;
    const good = move.kind === "fracture" ? after.fractured <= goal.length : !lost && (move.kind === "annul" || count(after) > count(state));
    if (good) { chance += p; continue; }
    const rank = table.move[at.get(key) ?? -1] ?? -1;
    if (rank >= 0) next.set(rank, (next.get(rank) ?? 0) + p);
  }
  const failed = 1 - chance;
  const risky = move.kind === "chaos" || move.kind === "annul" ? goal.flatMap((w, i) => (state.has[i] === OK && state.fractured !== i + 1 && (move.side === undefined || move.side === sideOf(w.kind)) ? [i] : [])) : [];
  const removable = item.mods.filter((m) => (m.kind === "prefix" || m.kind === "suffix") && !isFractured(m) && (move.side === undefined || move.side === sideOf(m.kind))).length;
  const why = [said(REASONS[move.kind])];
  if (rules.fixed.length && state.fractured === UNWANTED_PREFIX) why.push(said(say("The Fractured prefix isn't one you want: it keeps its place for good.")));
  if (rules.fixed.length && state.fractured === UNWANTED_SUFFIX) why.push(said(say("The Fractured suffix isn't one you want: it keeps its place for good.")));
  return {
    state: "guide",
    action: { method: move.method, omens: move.omens, ...(risky.length ? { risk: { slots: risky, of: removable, chance: loss } } : {}) },
    others: [], hope: said(HOPES[move.kind]), chance: Math.min(1, chance), cost, why,
    then: failed < 1e-9 ? [] : [...next].sort((a, b) => b[1] - a[1]).map(([rank, p]) => ({ move: problem.moves[rank]!, share: p / failed, same: problem.moves[rank] === move })),
  };
}

const indexes = new WeakMap<RingTable, Map<number, number>>();
function indexOf(table: RingTable): Map<number, number> {
  let at = indexes.get(table);
  if (!at) indexes.set(table, (at = new Map(Array.from(table.keys, (key, i) => [key, i]))));
  return at;
}
export const inTable = (table: RingTable, state: RingState) => reached(state) || indexOf(table).has(stateKey(state));
