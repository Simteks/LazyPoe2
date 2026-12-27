// Brings into linux/Cargo.toml what upstream changes in src-tauri/Cargo.toml: the version and the
// dependencies, without the ones that have a stand-in here. Run by update.sh; `--check` only says
// whether something would change.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const file = (path) => fileURLToPath(new URL(path, import.meta.url));
const STAND_INS = ["windows", "windows-future", "clipboard-win", "tauri", "tauri-plugin-global-shortcut", "tauri-plugin-updater"];

const upstream = readFileSync(file("../src-tauri/Cargo.toml"), "utf8").replaceAll("\r\n", "\n");
const version = upstream.match(/^version = "(.+)"$/m)?.[1];
const section = upstream.match(/^\[dependencies\]\n([\s\S]*?)(?=^\[|(?![\s\S]))/m)?.[1];
if (!version || !section) throw new Error("src-tauri/Cargo.toml isn't as expected: no version or no [dependencies].");
// Written another way, these would be missed here without a word.
const others = [...upstream.matchAll(/^\[(.*dependencies.*)\]$/gm)].map((m) => m[1]);
const unknown = others.filter((name) => !["dependencies", "build-dependencies"].includes(name));
if (unknown.length) console.warn(`Not brought over, look at them by hand: [${unknown.join("], [")}]`);

const dependencies = section
  .split("\n")
  .filter((line) => /^[\w-]+\s*=/.test(line) && !STAND_INS.includes(line.split("=")[0].trim()));

const target = file("Cargo.toml");
const before = readFileSync(target, "utf8");
const after = before
  .replace(/^version = ".*"$/m, `version = "${version}"`)
  .replace(/^(# upstream .*\n)[\s\S]*?(?=^# end of upstream)/m, (_, head) => `${head}${dependencies.join("\n")}\n`);

if (after === before) console.log(`linux/Cargo.toml is up to date (${version}).`);
else if (process.argv.includes("--check")) {
  console.error("linux/Cargo.toml doesn't match upstream: run node linux/sync.mjs");
  process.exit(1);
} else {
  writeFileSync(target, after);
  console.log(`linux/Cargo.toml: now as upstream ${version}.`);
}
