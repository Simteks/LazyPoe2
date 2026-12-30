// Asks the worker for the ring guide's calculation, and keeps the last ones: another copy of the same
// craft is only looked up.
import { inTable, type RingCase } from "./ring-guide";
import type { RingSolution } from "./ring-guide-solver";

const KEPT = 6;
const solved: { key: string; solution: RingSolution }[] = [];

/** The calculation already done for this craft, when it knows this ring. */
export const solvedCase = (asked: RingCase): RingSolution | undefined =>
  solved.find((s) => s.key === asked.key && (!s.solution.exact || inTable(s.solution.table, asked.read.state)))?.solution;

/** Calculates; returns what stops it. A calculation stopped answers nothing. */
export function solveCase(asked: RingCase, answer: (solution: RingSolution | undefined) => void): () => void {
  let worker: Worker;
  try {
    worker = new Worker(new URL("./ring-guide.worker.ts", import.meta.url), { type: "module" });
  } catch {
    answer(undefined);
    return () => {};
  }
  const end = (solution?: RingSolution) => {
    worker.terminate();
    if (solution) {
      solved.unshift({ key: asked.key, solution });
      solved.length = Math.min(solved.length, KEPT);
    }
    answer(solution);
  };
  worker.onmessage = (event: MessageEvent<RingSolution>) => end(event.data);
  worker.onerror = () => end();
  worker.postMessage(asked.problem);
  return () => worker.terminate();
}
