// The ring guide of Advanced Crafting (experimental): the calculation alone, without the game's data
// nor the interface, so that it runs in a worker. From plain numbers (weights, prices), it finds for
// every state a ring can be in the orb with the lowest average cost left until the goal.
//
// The idea (a ring's states, the orbs between them, the lowest average cost of the whole craft) comes
// from PoE Crafting Blueprint by purplecofe (GPL-3.0, github.com/purplecofe/poe-crafting-blueprint).
// The code is LazyPoe2's own, and so are the rules, weights and prices.
//
// A state says which wanted modifiers are there, at a tier accepted or too low, how many others fill
// each side, and what is Fractured. The others are only counted: which ones they are changes the
// chances very little, so their average weight is used.

/** Minimum modifier level of the orbs: none, Greater and Perfect Regal/Exalted/Chaos, Greater and Perfect Transmutation/Augmentation. */
export type LevelIndex = 0 | 1 | 2 | 3 | 4;
export type Side = 0 | 1;
/** What a wanted modifier is on the ring. */
export const ABSENT = 0, OK = 1, LOW = 2;
/** What is Fractured: nothing, one wanted modifier (1 + its rank), another prefix or suffix, or a wanted one at too low a tier. */
export const UNWANTED_PREFIX = 7, UNWANTED_SUFFIX = 8, WRONG = 9;

export interface RingState {
  rarity: 0 | 1 | 2;
  /** ABSENT, OK or LOW for each wanted modifier. */
  has: number[];
  /** Other prefixes and suffixes. */
  others: [number, number];
  fractured: number;
}
export interface RingMove {
  kind: "add" | "regal" | "essence" | "chaos" | "annul" | "fracture" | "restart";
  /** From which rarity. */
  from: 0 | 1 | 2;
  method: string;
  omens: string[];
  cost: number;
  level?: LevelIndex;
  /** The only side it adds to (Exalted Orb) or removes from (Chaos Orb, Annulment). */
  side?: Side;
  /** Modifiers added (Omen of Greater Exaltation: 2). */
  count?: number;
  /** Essence: the rank of the wanted modifier it guarantees. */
  gives?: number;
}
export interface RingProblem {
  /** For each wanted modifier: its side, and its weight at the tiers accepted and at the others, by level index. */
  wanted: { side: Side; ok: number[]; low: number[] }[];
  /** The other modifiers: their whole weight on each side, and what one of them takes away with it, by level index. */
  others: [{ all: number[]; one: number[] }, { all: number[]; one: number[] }];
  moves: RingMove[];
  start: RingState;
}
/** For each state reached (stateKey): the average cost left, and the rank of the move to make (-1: none). */
export interface RingTable {
  keys: Int32Array;
  cost: Float64Array;
  move: Int16Array;
}
export interface RingSolution {
  table: RingTable;
  /** False: not precise enough, no figure may be shown. */
  exact: boolean;
}

export const stateKey = (s: RingState) => ((s.has.reduce((n, h) => n * 3 + h, 0) * 4 + s.others[0]) * 4 + s.others[1]) * 30 + s.fractured * 3 + s.rarity;
export function readKey(key: number, wanted: number): RingState {
  const rarity = (key % 3) as RingState["rarity"];
  const fractured = Math.floor(key / 3) % 10;
  let rest = Math.floor(key / 30);
  const suffixes = rest % 4;
  const prefixes = Math.floor(rest / 4) % 4;
  rest = Math.floor(rest / 16);
  const has: number[] = [];
  for (let i = 0; i < wanted; i++) { has.unshift(rest % 3); rest = Math.floor(rest / 3); }
  return { rarity, has, others: [prefixes, suffixes], fractured };
}
/** The goal: a Rare ring with every wanted modifier, whatever the others are. */
export const reached = (s: RingState) => s.rarity === 2 && s.has.every((h) => h === OK);

type Odds = Map<number, number>;
const addTo = (odds: Odds, key: number, p: number) => odds.set(key, (odds.get(key) ?? 0) + p);
const max = (s: RingState) => (s.rarity === 2 ? 3 : s.rarity);
const usedOn = (problem: RingProblem, s: RingState, side: Side) => s.others[side] + problem.wanted.reduce((n, w, i) => n + (w.side === side && s.has[i] !== ABSENT ? 1 : 0), 0);

/** One modifier added at random. False when nothing can be added. */
function added(problem: RingProblem, s: RingState, level: LevelIndex, only: Side | undefined, p: number, out: (s: RingState, p: number) => void): boolean {
  const open = ([0, 1] as Side[]).filter((side) => (only === undefined || only === side) && usedOn(problem, s, side) < max(s));
  const free = problem.wanted.flatMap((w, i) => (s.has[i] === ABSENT && open.includes(w.side) ? [i] : []));
  const otherWeight = (side: Side) => Math.max(0, problem.others[side].all[level]! - s.others[side] * problem.others[side].one[level]!);
  let total = 0;
  for (const side of open) total += otherWeight(side);
  for (const i of free) total += problem.wanted[i]!.ok[level]! + problem.wanted[i]!.low[level]!;
  if (total <= 0) return false;
  for (const i of free)
    for (const h of [OK, LOW]) {
      const weight = (h === OK ? problem.wanted[i]!.ok : problem.wanted[i]!.low)[level]!;
      if (weight > 0) out({ ...s, has: s.has.map((x, k) => (k === i ? h : x)) }, (p * weight) / total);
    }
  for (const side of open) {
    const weight = otherWeight(side);
    if (weight > 0) out({ ...s, others: side ? [s.others[0], s.others[1] + 1] : [s.others[0] + 1, s.others[1]] }, (p * weight) / total);
  }
  return true;
}
/** One modifier removed at random, never a Fractured one. */
function removed(problem: RingProblem, s: RingState, only: Side | undefined, out: (s: RingState, p: number) => void): boolean {
  const gone: [RingState, number][] = [];
  problem.wanted.forEach((w, i) => {
    if (s.has[i] !== ABSENT && s.fractured !== i + 1 && (only === undefined || only === w.side)) gone.push([{ ...s, has: s.has.map((x, k) => (k === i ? ABSENT : x)) }, 1]);
  });
  for (const side of [0, 1] as Side[]) {
    const n = s.others[side] - (s.fractured === (side ? UNWANTED_SUFFIX : UNWANTED_PREFIX) ? 1 : 0);
    if (n > 0 && (only === undefined || only === side)) gone.push([{ ...s, others: side ? [s.others[0], s.others[1] - 1] : [s.others[0] - 1, s.others[1]] }, n]);
  }
  const total = gone.reduce((n, g) => n + g[1], 0);
  for (const [left, n] of gone) out(left, n / total);
  return total > 0;
}

/** Where a move leads and with what chance; undefined when it can't be made. */
export function movesTo(problem: RingProblem, s: RingState, m: RingMove): Odds | undefined {
  // A wanted modifier Fractured at too low a tier closes the ring to the goal for good.
  if (m.kind !== "restart" && (m.from !== s.rarity || s.fractured === WRONG)) return undefined;
  const odds: Odds = new Map();
  const put = (x: RingState, p: number) => addTo(odds, stateKey(x), p);
  switch (m.kind) {
    case "restart":
      if (s.rarity === 0) return undefined;
      put({ rarity: 0, has: s.has.map(() => ABSENT), others: [0, 0], fractured: 0 }, 1);
      return odds;
    case "add": {
      // Transmutation makes the ring Magic first.
      const on = s.rarity === 0 ? { ...s, rarity: 1 as const } : s;
      if (m.count !== 2) return added(problem, on, m.level!, m.side, 1, put) ? odds : undefined;
      if (usedOn(problem, s, 0) + usedOn(problem, s, 1) > 4) return undefined;
      let whole = true;
      const first = added(problem, on, m.level!, undefined, 1, (x, p) => { whole = added(problem, x, m.level!, undefined, p, put) && whole; });
      return first && whole ? odds : undefined;
    }
    case "regal":
      return added(problem, { ...s, rarity: 2 }, m.level!, undefined, 1, put) ? odds : undefined;
    case "essence":
      if (s.has[m.gives!] !== ABSENT) return undefined;
      put({ ...s, rarity: 2, has: s.has.map((h, i) => (i === m.gives ? OK : h)) }, 1);
      return odds;
    case "annul":
      return removed(problem, s, m.side, put) ? odds : undefined;
    case "chaos": {
      let whole = true;
      const any = removed(problem, s, m.side, (left, p) => { whole = added(problem, left, m.level!, undefined, p, put) && whole; });
      return any && whole ? odds : undefined;
    }
    case "fracture": {
      const n = usedOn(problem, s, 0) + usedOn(problem, s, 1);
      if (s.fractured || n < 4) return undefined;
      s.has.forEach((h, i) => { if (h !== ABSENT) put({ ...s, fractured: h === OK ? i + 1 : WRONG }, 1 / n); });
      if (s.others[0]) put({ ...s, fractured: UNWANTED_PREFIX }, s.others[0] / n);
      if (s.others[1]) put({ ...s, fractured: UNWANTED_SUFFIX }, s.others[1] / n);
      return odds;
    }
  }
}

/** Every state reached from the start, with its moves: flat lists, the only form fast enough. */
function explore(problem: RingProblem) {
  const ids = new Map<number, number>();
  const states: RingState[] = [];
  const idOf = (key: number) => {
    let id = ids.get(key);
    if (id === undefined) { ids.set(key, (id = states.length)); states.push(readKey(key, problem.wanted.length)); }
    return id;
  };
  idOf(stateKey(problem.start));
  const first = [0], move: number[] = [], from = [0], to: number[] = [], chance: number[] = [];
  for (let id = 0; id < states.length; id++) {
    const s = states[id]!;
    if (!reached(s))
      problem.moves.forEach((m, rank) => {
        const odds = movesTo(problem, s, m);
        // Nothing would change: not a move.
        if (!odds || (odds.size === 1 && odds.has(stateKey(s)))) return;
        for (const [key, p] of odds) { to.push(idOf(key)); chance.push(p); }
        move.push(rank);
        from.push(to.length);
      });
    first.push(move.length);
  }
  return { ids, states, first: Int32Array.from(first), move: Int16Array.from(move), from: Int32Array.from(from), to: Int32Array.from(to), chance: Float64Array.from(chance) };
}

export function solveRing(problem: RingProblem): RingSolution {
  const { ids, states, first, move, from, to, chance } = explore(problem);
  const n = states.length;
  const price = problem.moves.map((m) => m.cost);

  // --- States the goal can surely be reached from, and a first plan that gets there: each round keeps
  // the moves that never leave them, and looks backwards from the goal.
  const alive = new Uint8Array(n).fill(1);
  const plan = new Int32Array(n).fill(-1);
  const goals = states.map(reached);
  for (;;) {
    const near = new Uint8Array(n);
    plan.fill(-1);
    goals.forEach((g, s) => { if (g) near[s] = 1; });
    for (let more = true; more;) {
      more = false;
      const found: number[] = [];
      for (let s = 0; s < n; s++) {
        if (near[s] || !alive[s]) continue;
        for (let a = first[s]!; a < first[s + 1]! && !near[s]; a++) {
          let safe = true, closer = false;
          for (let k = from[a]!; k < from[a + 1]!; k++) { safe &&= !!alive[to[k]!]; closer ||= !!near[to[k]!]; }
          if (safe && closer) { plan[s] = a; found.push(s); break; }
        }
      }
      // Together at the end of the round: a state only counts on nearer ones.
      for (const s of found) { near[s] = 1; more = true; }
    }
    let same = true;
    for (let s = 0; s < n; s++) if (alive[s] && !near[s]) { alive[s] = 0; same = false; }
    if (same) break;
  }

  // --- The plan's cost, then a better move wherever there is one, until there is none.
  const live = [...states.keys()].filter((s) => alive[s] && !goals[s]);
  const cost = new Float64Array(n);
  for (let s = 0; s < n; s++) if (!alive[s]) cost[s] = Infinity;
  const usable = new Uint8Array(move.length);
  for (const s of live) for (let a = first[s]!; a < first[s + 1]!; a++) {
    usable[a] = 1;
    for (let k = from[a]!; k < from[a + 1]!; k++) if (!alive[to[k]!]) { usable[a] = 0; break; }
  }
  const total = (a: number) => { let q = price[move[a]!]!; for (let k = from[a]!; k < from[a + 1]!; k++) q += chance[k]! * cost[to[k]!]!; return q; };
  let exact = true;
  for (let round = 0; ; round++) {
    exact = evaluate(live, plan, { from, to, chance }, (s) => price[move[plan[s]!]!]!, cost);
    if (!exact || round > 200) { exact = false; break; }
    let better = false;
    for (const s of live) {
      let best = cost[s]! * (1 - 1e-5);
      for (let a = first[s]!; a < first[s + 1]!; a++) {
        if (!usable[a]) continue;
        const q = total(a);
        if (q < best) { best = q; plan[s] = a; better = true; }
      }
    }
    if (!better) break;
  }
  const keys = new Int32Array(n), chosen = new Int16Array(n);
  for (const [key, id] of ids) { keys[id] = key; chosen[id] = plan[id]! < 0 || !alive[id] ? -1 : move[plan[id]!]!; }
  return { table: { keys, cost, move: chosen }, exact };
}

/**
 * The average cost of a plan from each state: cost = price + chances × cost of what follows. Solved by
 * BiCGSTAB, prepared by one pass over the states; a long craft (one chance in thousands) would take
 * a plain repetition far too long. True once each line is right to a ten millionth of its own price, so
 * the whole cost is too.
 */
function evaluate(live: number[], plan: Int32Array, { from, to, chance }: { from: Int32Array; to: Int32Array; chance: Float64Array }, priceOf: (s: number) => number, cost: Float64Array): boolean {
  const n = live.length;
  if (!n) return true;
  // Nearest states last: the pass goes from the end.
  const rank = new Int32Array(cost.length).fill(-1);
  live.forEach((s, i) => { rank[s] = i; });
  const b = Float64Array.from(live, priceOf);
  const own = new Float64Array(n);
  live.forEach((s, i) => { let d = 1; for (let k = from[plan[s]!]!; k < from[plan[s]! + 1]!; k++) if (to[k] === s) d -= chance[k]!; own[i] = d; });
  /** y = x - chances × x. */
  const apply = (x: Float64Array, y: Float64Array) => {
    for (let i = 0; i < n; i++) {
      const a = plan[live[i]!]!;
      let v = x[i]!;
      for (let k = from[a]!; k < from[a + 1]!; k++) { const j = rank[to[k]!]!; if (j >= 0) v -= chance[k]! * x[j]!; }
      y[i] = v;
    }
  };
  const prepare = (r: Float64Array, z: Float64Array) => {
    for (let i = n - 1; i >= 0; i--) {
      const a = plan[live[i]!]!;
      let v = r[i]!;
      for (let k = from[a]!; k < from[a + 1]!; k++) { const j = rank[to[k]!]!; if (j > i) v += chance[k]! * z[j]!; }
      z[i] = v / own[i]!;
    }
  };
  const x = Float64Array.from(live, (s) => cost[s]!);
  const r = new Float64Array(n);
  const residual = () => { apply(x, r); let worst = 0; for (let i = 0; i < n; i++) { r[i] = b[i]! - r[i]!; worst = Math.max(worst, Math.abs(r[i]!) / b[i]!); } return worst; };
  const dot = (u: Float64Array, v: Float64Array) => { let sum = 0; for (let i = 0; i < n; i++) sum += u[i]! * v[i]!; return sum; };
  const GOOD = 1e-7;
  let done = residual() <= GOOD;
  for (let start = 0; start < 40 && !done; start++) {
    const r0 = r.slice(), p = new Float64Array(n), v = new Float64Array(n), y = new Float64Array(n), z = new Float64Array(n), t = new Float64Array(n);
    let rho = 1, alpha = 1, omega = 1;
    for (let it = 1; it <= 400; it++) {
      const next = dot(r0, r);
      if (!Number.isFinite(next) || Math.abs(next) < 1e-300) break;
      const beta = (next / rho) * (alpha / omega);
      rho = next;
      for (let i = 0; i < n; i++) p[i] = r[i]! + beta * (p[i]! - omega * v[i]!);
      prepare(p, y);
      apply(y, v);
      alpha = rho / dot(r0, v);
      for (let i = 0; i < n; i++) r[i] = r[i]! - alpha * v[i]!;
      prepare(r, z);
      apply(z, t);
      const tt = dot(t, t);
      omega = tt > 0 ? dot(t, r) / tt : 0;
      let worst = 0;
      for (let i = 0; i < n; i++) {
        x[i] = x[i]! + alpha * y[i]! + omega * z[i]!;
        r[i] = r[i]! - omega * t[i]!;
        worst = Math.max(worst, Math.abs(r[i]!) / b[i]!);
      }
      if (!(worst > GOOD / 2) || !omega) break;
    }
    if (x.some((c) => !Number.isFinite(c))) x.fill(0);
    done = residual() <= GOOD;
  }
  live.forEach((s, i) => { cost[s] = x[i]!; });
  return done && x.every((c) => Number.isFinite(c) && c > 0);
}
