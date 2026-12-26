import { describe, expect, it } from "vitest";
import modData from "../../src/data/mod-data.json";
import { compactJson } from "./compact";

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
});
