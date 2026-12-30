import { describe, expect, it } from "vitest";
import modData from "../../src/data/mod-data.json";
import { compactJson, compactStorage } from "./compact";

describe("the mod data as it is saved", () => {
  it("reads back the same", () => {
    const value = { "Maître œuvre": ["’", "Кинжалы", "아이템", "😀", "\\u00e9", 'a "quote"\n'] };
    expect(JSON.parse(compactJson(JSON.stringify(value)))).toEqual(value);
  });

  it("fits in WebKit's 5 MB, with room for the rest", () => {
    const text = compactJson(JSON.stringify(modData));
    expect(/^[\x00-\x7f]*$/.test(text)).toBe(true);
    expect(text.length).toBeLessThan(4.5 * 1024 * 1024);
    expect(JSON.parse(text)).toEqual(modData);
  });

  it("is made smaller by the storage itself, and nothing else is changed", () => {
    class Kept {
      items: Record<string, string> = {};
      setItem(key: string, value: string) { this.items[key] = value; }
    }
    const kept = new Kept();
    compactStorage(kept as unknown as Storage);
    const large = JSON.stringify(modData);
    kept.setItem("data", large);
    kept.setItem("small", '{"a":"’"}');
    kept.setItem("text", "’".repeat(1_000_001));
    expect(kept.items.data).toBe(compactJson(large));
    expect([kept.items.small, kept.items.text!.length, kept.items.text![0]]).toEqual(['{"a":"’"}', 1_000_001, "’"]);
  });
});
