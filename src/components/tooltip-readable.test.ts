// @vitest-environment view
// Without a text recognition of Windows to read the tooltip with, the options say so, and what to do.
import { afterAll, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import { createViewApp, ViewNode } from "./view-nodes";
import TooltipMarkSettings from "./TooltipMarkSettings.vue";

const windows = vi.hoisted(() => {
  const state = { readable: false, focus: [] as (() => Promise<void>)[] };
  vi.stubGlobal("window", { addEventListener: (_: string, f: () => Promise<void>) => state.focus.push(f), removeEventListener() {} });
  return state;
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: async (command: string) => (command === "tooltip_readable" ? windows.readable : null) }));
afterAll(() => void vi.unstubAllGlobals());

it("says when Windows can't read the tooltip, until it can", async () => {
  const marks = { enabled: true, delayMs: 50, tierLabels: true, tiers: [1, 2], tierColor: "#ffc53d", good: "#00ff00", fair: "#ffaa00", low: "#ff0000" };
  const root = new ViewNode("root");
  createViewApp(TooltipMarkSettings, { marks }).mount(root);
  const settle = async () => {
    await new Promise((done) => setTimeout(done));
    await nextTick();
  };
  await settle();
  expect(root.text).toContain("Windows has no text recognition");
  expect(root.text).toContain("Add-WindowsCapability -Online");
  windows.readable = true;
  await windows.focus[0]!();
  await settle();
  expect(root.text).not.toContain("Windows has no text recognition");
  expect(root.text).toContain("Colour the game's own tooltip");
});
