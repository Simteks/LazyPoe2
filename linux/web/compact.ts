// WebKit gives a page 5 MB of local storage and stores a text at two bytes a character as soon as
// one of them is outside Latin-1: the mod data (3.5 million characters, a handful of them so) didn't
// fit, and newer data was never kept. `vite.config.ts` passes it through here before it is saved.

/** The same JSON in ASCII only, and held as such: WebKit stores it at one byte a character. */
export function compactJson(json: string): string {
  const ascii = json.replace(/[^\x00-\x7f]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, "0")}`);
  // Replacing in a two-byte text leaves a two-byte text: made again from its bytes.
  return new TextDecoder().decode(new TextEncoder().encode(ascii));
}
