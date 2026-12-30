// The ring guide's calculation, away from the interface: a long one never freezes the window.
import { solveRing, type RingProblem } from "./ring-guide-solver";

self.onmessage = (event: MessageEvent<RingProblem>) => {
  self.postMessage(solveRing(event.data));
};
