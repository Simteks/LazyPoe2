// @vitest-environment view
import { afterAll, beforeAll, expect, it, vi } from "vitest";
import { nextTick, type Component } from "vue";
import AdvancedCrafting from "./AdvancedCrafting.vue";
import { click, createViewApp, enter, ViewNode } from "./view-nodes";
import { language } from "../i18n";
import { parseItem } from "../item/parser";
import { solveRing, type RingProblem } from "../item/ring-guide-solver";
import { prices } from "../prices";
import rareGloves from "../item/fixtures/rare-gloves.txt?raw";

vi.hoisted(() => {
  vi.stubGlobal("window", { addEventListener() {} });
  vi.stubGlobal("localStorage", { getItem: () => null, setItem() {} });
});
/** The worker, answering when told to. */
const asked: { problem: RingProblem; answer: () => void; stopped: boolean }[] = [];
class FakeWorker {
  onmessage?: (event: { data: unknown }) => void;
  mine?: (typeof asked)[number];
  postMessage(problem: RingProblem) {
    // As between two threads: what isn't plain data can't go through.
    const copy = structuredClone(problem);
    asked.push((this.mine = { problem: copy, stopped: false, answer: () => { if (!this.mine!.stopped) this.onmessage?.({ data: solveRing(copy) }); } }));
  }
  terminate() { if (this.mine) this.mine.stopped = true; }
}
beforeAll(() => {
  vi.stubGlobal("document", { activeElement: null });
  vi.stubGlobal("Document", class {});
  vi.stubGlobal("ShadowRoot", class {});
  vi.stubGlobal("self", { location: new URL("http://localhost/") });
  vi.stubGlobal("Worker", FakeWorker);
  const values = { "Greater Orb of Transmutation": 0.18, "Greater Orb of Augmentation": 0.45, "Regal Orb": 0.78, "Exalted Orb": 1, "Essence of the Body": 9.5 };
  prices.snapshot = { league: "Test", fetchedAt: Date.now(), values, units: { exalted: 1 } };
});
afterAll(() => { vi.unstubAllGlobals(); });

function open(copy: string) {
  const root = new ViewNode("root");
  const app = createViewApp(AdvancedCrafting as Component, { item: parseItem(copy)!, units: ["exalted"], showChances: true });
  const problems: string[] = [];
  app.config.warnHandler = (message) => problems.push(message);
  app.config.errorHandler = (error) => problems.push(String(error));
  app.mount(root);
  return { root, problems, close: () => app.unmount() };
}
const NORMAL = "Item Class: Rings\nRarity: Normal\nSapphire Ring\n--------\nItem Level: 82";
const MAGIC = `Item Class: Rings\nRarity: Magic\nVirile Sapphire Ring\n--------\nItem Level: 82\n--------\n{ Prefix Modifier "Virile" (Tier: 1) — Life }\n+128(120-139) to maximum Life`;
const guides = (root: ViewNode) => root.all("div", "guide");

it("isn't shown on anything but a ring", () => {
  const { root, close } = open(rareGloves);
  expect(guides(root)).toHaveLength(2);
  close();
});

it("guides a ring in the background, then follows its next copy without calculating again", async () => {
  const first = open(NORMAL);
  const guide = () => guides(first.root)[2]!;
  await click(guide().all("button", "toggle")[0]!);
  expect(guide().all("button", "apply")[0]!.props.disabled).toBe(true);
  await enter(guide().all("select", "family")[0]!, "prefix:IncreasedLife");
  await enter(guide().all("select", "worst")[0]!, "3");
  const spare = guide().all("label", "spare")[0]!.all("input")[0]!;
  (spare.props["onUpdate:modelValue"] as (n: number) => void)(5);
  await nextTick();
  await click(guide().all("button", "apply")[0]!);

  // While it calculates: said, and no figure.
  expect(guide().text).toContain("Working it out");
  expect(guide().all("div", "now")).toHaveLength(0);
  expect(asked).toHaveLength(1);
  asked[0]!.answer();
  await nextTick();
  expect(guide().text).toContain("Next orb");
  expect(guide().text).toContain("Greater Orb of Transmutation");
  expect(guide().text).toMatch(/Average cost left, this orb included:\s*≈ [\d.]+ ex/);
  expect(guide().text).toContain("purplecofe");
  // What has no price is named.
  expect(guide().text).toContain("Left out, no price known");

  // The step opens in the simulation, as any other.
  await click(guide().all("p", "action")[0]!.all("button", "apply")[0]!);
  expect(first.root.all("h3", "name")[0]!.text).toContain("Greater Orb of Transmutation");
  expect(first.problems).toEqual([]);
  first.close();

  for (const lang of ["fr", "es", "ru", "ko", "zh-Hant"] as const) {
    language.value = lang;
    const next = open(MAGIC);
    expect(asked).toHaveLength(1);
    expect(guides(next.root)[2]!.all("div", "now")).toHaveLength(1);
    expect(guides(next.root)[2]!.all("li", "got")).toHaveLength(1);
    expect(guides(next.root)[2]!.text).not.toMatch(/Next orb|Average cost|If not|the lowest/);
    expect(next.problems).toEqual([]);
    next.close();
  }
  language.value = "en";
});

it("a corrupted ring, or no prices: a message, no figure", async () => {
  const corrupted = open(`${MAGIC}\n--------\nCorrupted`);
  expect(guides(corrupted.root)[2]!.text).toContain("Corrupted items can't be modified.");
  expect(guides(corrupted.root)[2]!.all("div", "now")).toHaveLength(0);
  corrupted.close();
  const kept = prices.snapshot;
  prices.snapshot = null;
  const none = open(NORMAL);
  expect(guides(none.root)[2]!.text).toContain("No prices yet");
  expect(guides(none.root)[2]!.all("strong", "figure")).toHaveLength(0);
  none.close();
  prices.snapshot = kept;
});
