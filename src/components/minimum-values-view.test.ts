// @vitest-environment view
// The price check's slider for every minimum at once: what it moves, what it leaves alone, and that it
// searches nothing by itself.
import { afterAll, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { h, nextTick, reactive, type Component } from "vue";
import demo from "../../scripts/screenshots/demo.ts?raw";
import rareGloves from "../item/fixtures/rare-gloves.txt?raw";
import waystone from "../item/fixtures/rare-waystone.txt?raw";
import { click, createViewApp, enter, ViewNode } from "./view-nodes";

const calls = vi.hoisted(() => {
  vi.stubGlobal("window", { addEventListener() {} });
  vi.stubGlobal("localStorage", { getItem: () => null, setItem() {} });
  return { invoke: vi.fn() };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: calls.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
const { default: TradePanel } = await import("./TradePanel.vue");
const { readItem } = await import("../mod-data");

beforeAll(() => { vi.stubGlobal("document", { activeElement: null }); });
afterAll(() => { vi.unstubAllGlobals(); });
beforeEach(() => {
  calls.invoke.mockReset();
  calls.invoke.mockImplementation(async (command: string) => (command === "trade_search" ? { id: "s", total: 0, result: [] } : command === "price_leagues" ? [] : false));
});
const ORO = demo.replace(/\r/g, "").split('"made-oro": `')[1]!.split("`")[0]!;
const flush = async () => { for (let i = 0; i < 20; i++) await Promise.resolve(); };

async function open(text: string, options: object = {}) {
  const root = new ViewNode("root");
  const props = reactive({ item: readItem(text)!, league: "Standard", options });
  const problems: string[] = [];
  const app = createViewApp({ render: () => h(TradePanel as Component, { ...props }) } as Component, {});
  app.config.warnHandler = (message) => problems.push(message);
  app.config.errorHandler = (error) => problems.push(String(error));
  app.mount(root);
  await flush();
  const bar = () => root.all("div", "percent")[0];
  const row = (label: string) => root.all("div", "row").find((r) => r.text.includes(label))!;
  return {
    root, props, problems, bar, row,
    share: () => bar()!.all("input")[0]!.props.value,
    move: async (to: number) => { (bar()!.all("input")[0]!.props.onInput as (e: object) => void)({ target: { value: String(to) } }); await nextTick(); },
    min: (label: string) => row(label).all("input", "min")[0]!.props.value,
    max: (label: string) => row(label).all("input", "min")[1]!.props.value,
    ticks: () => root.all("div", "row").map((r) => !!r.all("input")[0]!.props.checked),
    press: (text: string) => click(root.all("button").find((b) => b.text.trim().startsWith(text))!),
    close: () => app.unmount(),
  };
}
const searches = () => calls.invoke.mock.calls.filter(([c]) => c === "trade_search");

it("moves every minimum, not the ticks, and searches only when asked", async () => {
  const v = await open(ORO);
  expect(v.share()).toBe(100);
  expect(v.min("Adds 256")).toBe(331);
  const ticks = v.ticks();
  expect(searches()).toHaveLength(1);
  await v.move(80);
  expect(v.share()).toBe(80);
  expect(v.bar()!.text).toContain("80% of the item's");
  expect([v.min("Adds 256"), v.min("Attack Speed")]).toEqual([264, 14]);
  expect(v.ticks()).toEqual(ticks);
  await flush();
  expect(searches()).toHaveLength(1);
  expect(v.root.text).toContain("ticks changed: search again");
  await v.press("Search prices");
  await flush();
  expect(searches()).toHaveLength(2);
  expect(JSON.stringify(searches()[1])).toContain('"min":264');
  expect(v.root.text).not.toContain("ticks changed: search again");
  expect(v.problems).toEqual([]);
  v.close();
});

it("starts from the options, goes back there with Similar, to 100 with Exact, and for a new item", async () => {
  const options = { minPercent: 90 };
  const v = await open(ORO, options);
  expect([v.share(), v.min("Adds 256")]).toEqual([90, 297]);
  await v.press("Exact");
  expect([v.share(), v.min("Adds 256")]).toEqual([100, 331]);
  await v.move(50);
  expect(v.min("Adds 256")).toBe(165);
  await v.press("Similar");
  expect([v.share(), v.min("Adds 256")]).toEqual([90, 297]);
  await v.move(60);
  v.props.item = readItem(rareGloves)!;
  await flush();
  expect(v.share()).toBe(90);
  expect(options).toEqual({ minPercent: 90 });
  expect(calls.invoke.mock.calls.some(([c]) => /setting/.test(c))).toBe(false);
  v.close();
});

it("keeps what was set by hand, a cleared box too, until a preset is chosen", async () => {
  const v = await open(ORO);
  await enter(v.row("Adds 256").all("input", "min")[0]!, "300");
  await enter(v.row("Attack Speed").all("input", "min")[1]!, "20");
  await v.move(70);
  expect(v.min("Adds 256")).toBe(300);
  expect([v.min("Attack Speed"), v.max("Attack Speed")]).toEqual([18, 20]);
  await enter(v.row("Adds 256").all("input", "min")[0]!, "");
  await v.move(60);
  expect(v.min("Adds 256")).toBeUndefined();
  await v.press("Similar");
  await v.move(70);
  expect([v.min("Adds 256"), v.min("Attack Speed"), v.max("Attack Speed")]).toEqual([231, 12, undefined]);
  // The row's own slider counts as set by hand too.
  (v.row("Adds 256").all("input", "slider")[0]!.props.onInput as (e: object) => void)({ target: { value: "290" } });
  await v.move(50);
  expect(v.min("Adds 256")).toBe(290);
  v.close();
});

it("a row ticked afterwards has the current share", async () => {
  const v = await open(ORO);
  await v.press("Untick all");
  await v.move(80);
  expect(v.ticks().some(Boolean)).toBe(false);
  await enter(v.row("Adds 256").all("input")[0]!, "");
  expect([v.row("Adds 256").all("input")[0]!.props.checked, v.min("Adds 256")]).toEqual([true, 264]);
  v.close();
});

it("a waystone's tier stays exact, its stats follow", async () => {
  const v = await open(waystone);
  const tier = v.min("Waystone Tier");
  const before = v.root.all("input", "min").map((i) => i.props.value);
  await v.move(50);
  expect([v.min("Waystone Tier"), v.max("Waystone Tier")]).toEqual([tier, tier]);
  expect(v.root.all("input", "min").map((i) => i.props.value)).not.toEqual(before);
  v.close();
});

it("isn't shown when it would change nothing", async () => {
  const plain = await open("Item Class: Rings\nRarity: Normal\nIron Ring\n--------\nItem Level: 80\n--------\nAdds 1 to 4 Physical Damage to Attacks (implicit)");
  expect(plain.bar()).toBeUndefined();
  plain.close();
  const hidden = await open("Item Class: Jewels\nRarity: Unique\nDiamond\n--------\nItem Level: 82\n--------\nUnidentified");
  expect(hidden.bar()).toBeUndefined();
  hidden.close();
});
