// @vitest-environment view
// The price check's results: in a second panel beside the filters when the game has the room (overlay.rs says
// where: its own tests), under them otherwise. The overlay's page, its backend played by the test.
import { afterAll, beforeAll, beforeEach, expect, it, vi } from "vitest";
import rareGloves from "./item/fixtures/rare-gloves.txt?raw";
import { click, createViewApp, ViewNode } from "./components/view-nodes";

const app = vi.hoisted(() => {
  const nothing = () => {};
  vi.stubGlobal("window", { addEventListener: nothing, removeEventListener: nothing, clearTimeout, setTimeout, setInterval, clearInterval, innerWidth: 520, innerHeight: 600, devicePixelRatio: 1, screen: { availWidth: 1920 }, matchMedia: () => ({ matches: false, addEventListener: nothing, removeEventListener: nothing }) });
  vi.stubGlobal("localStorage", { getItem: () => null, setItem: nothing, removeItem: nothing });
  vi.stubGlobal("getComputedStyle", () => ({ borderRightWidth: "0", paddingRight: "0" }));
  for (const name of ["MutationObserver", "ResizeObserver"]) vi.stubGlobal(name, class { observe() {} disconnect() {} });
  return { invoke: vi.fn(), listeners: new Map<string, Set<(e: { payload: unknown }) => void>>() };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: app.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, f: (e: { payload: unknown }) => void) => {
    if (!app.listeners.has(name)) app.listeners.set(name, new Set());
    app.listeners.get(name)!.add(f);
    return () => app.listeners.get(name)!.delete(f);
  },
  emit: async () => {},
}));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.0.0" }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ label: "overlay", outerPosition: async () => ({ x: 0, y: 0 }), onResized: async () => () => {} }) }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({ getCurrentWebviewWindow: () => ({ label: "overlay" }) }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("./hidden-beneath", () => ({ useHiddenBeneath: () => {} }));
const { default: OverlayView } = await import("./views/OverlayView.vue");

const flush = async () => { for (let i = 0; i < 12; i++) await new Promise((r) => setTimeout(r)); };
const emit = async (name: string, payload: unknown) => { for (const f of [...(app.listeners.get(name) ?? [])]) f({ payload }); await flush(); };
const sent = (command: string) => app.invoke.mock.calls.filter(([c]) => c === command).map(([, args]) => args as Record<string, any>);
const all = (node: ViewNode): ViewNode[] => [node, ...node.children.flatMap(all)];
const byClass = (root: ViewNode, cls: string) => all(root).find((n) => String(n.props.class ?? "").split(/\s+/).includes(cls));
let room: "left" | "right" | null = "right";
let twoColumns = true;
let answer: Promise<unknown> | null = null;
let close = () => {};
async function check(trade: "panel" | null = "panel") {
  const root = new ViewNode("root");
  const mounted = createViewApp(OverlayView, {});
  mounted.config.warnHandler = () => {};
  mounted.config.errorHandler = (e) => { throw e; };
  mounted.mount(root);
  close = () => mounted.unmount();
  await flush();
  await emit("item-copy", { status: "copied", text: rareGloves, trade, window: "overlay" });
  return root;
}
const lastFit = () => sent("show_overlay").slice(-1)[0]!;
const inside = (root: ViewNode) => !!byClass(byClass(root, "prices-panel")!, "prices");
beforeAll(() => {
  vi.stubGlobal("document", { activeElement: null, addEventListener: () => {}, removeEventListener: () => {}, documentElement: { style: { setProperty: () => {}, removeProperty: () => {} }, classList: { add: () => {}, remove: () => {}, toggle: () => {} } } });
});
beforeEach(() => {
  close(); close = () => {};
  app.listeners.clear();
  [room, twoColumns, answer] = ["right", true, null];
  app.invoke.mockReset();
  app.invoke.mockImplementation(async (command: string, args: any) => {
    if (command === "price_leagues") return new Promise(() => {});
    if (command === "get_settings") return { language: "en", overlay: { scale: 1, opacity: 1, pinnedStays: true, twoColumns }, prices: { enabled: false, league: "Standard", units: [] }, trade: {} };
    if (command === "overlay_room") return { width: 1900, height: 1000 };
    if (command === "overlay_side") return room;
    if (command === "trade_search") { await answer; return { id: "s", total: 1, result: ["a"] }; }
    if (command === "trade_fetch") return args.ids.map((id: string) => ({ id, listing: { price: { amount: 5, currency: "divine" }, account: { name: "Seller#1" }, indexed: "2026-12-22T00:00:00Z" }, item: { typeLine: "Gloves" } }));
    return command === "supporter_status";
  });
});
afterAll(() => { close(); vi.unstubAllGlobals(); });

it("keeps its width until the prices come, then opens them beside the filters", async () => {
  let come = (_: unknown) => {};
  answer = new Promise((r) => (come = r));
  const root = await check();
  expect(lastFit()).toMatchObject({ contentWidth: 520 });
  expect(sent("overlay_side")).toEqual([]);
  come(null);
  await flush();
  expect(sent("overlay_side")).toEqual([{ contentWidth: 520, pageScale: 1 }]);
  // The filters' own edge stays, the window grows past the other one, and only downwards.
  expect(lastFit()).toMatchObject({ contentWidth: 1040, how: { refit: true, inPlace: true, hold: "left", down: true } });
  expect(inside(root)).toBe(true);
  expect(byClass(root, "prices")!.text).toContain("Divine");
  // Back to the mods: one column again, from the same edge.
  await click(all(root).find((n) => n.tag === "button" && n.text === "Back to the mods")!);
  await flush();
  expect(lastFit()).toMatchObject({ contentWidth: 610, how: { hold: "left", down: false } }); // With the currencies.
});
it("holds the right edge when the only room is at the left", async () => {
  room = "left";
  const root = await check();
  expect(lastFit()).toMatchObject({ contentWidth: 1040, how: { hold: "right", down: true } });
  expect(inside(root)).toBe(true);
});
it("keeps them under the filters without room, or with one column chosen in the options", async () => {
  for (const [side, columns] of [[null, true], ["right", false]] as const) {
    [room, twoColumns] = [side, columns];
    app.invoke.mockClear();
    const root = await check();
    expect(sent("show_overlay").every((s) => s.contentWidth === 520 && !s.how.hold)).toBe(true);
    expect(sent("overlay_side").length > 0).toBe(columns);
    expect(inside(root)).toBe(false);
    expect(byClass(root, "prices")!.text).toContain("Divine");
    close();
    app.listeners.clear();
  }
});
it("never widens a pinned window", async () => {
  const root = await check(null);
  await click(byClass(root, "pin")!);
  await flush();
  app.invoke.mockClear();
  await click(byClass(root, "trade")!);
  await flush();
  expect(byClass(root, "prices")!.text).toContain("Divine");
  expect(inside(root)).toBe(false);
  expect(sent("overlay_side").concat(sent("show_overlay"))).toEqual([]);
  expect(sent("fit_overlay_height").length).toBeGreaterThan(0);
});
