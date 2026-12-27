// Signs the packages of a release and writes latest.json, the list the app looks for updates in
// (crates/tauri-plugin-updater). Arguments: the release's tag, the folder of the packages.
// The key is in TAURI_SIGNING_PRIVATE_KEY; Tauri's CLI must be installed (npm ci).
import { execFileSync } from "node:child_process";
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const [tag, folder] = process.argv.slice(2);
const [, version, release] = tag?.match(/^linux-v(\d+\.\d+\.\d+)-(\d+)$/) ?? [];
if (!version || !folder) throw new Error("Usage: latest-json.mjs linux-v0.3.46-1 <folder>");
if (!process.env.TAURI_SIGNING_PRIVATE_KEY) {
  throw new Error("TAURI_SIGNING_PRIVATE_KEY is missing: see \"The key of the updates\" in linux/README.md.");
}
process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ??= "";

/** The second line of a minisign file: two letters, the key's number (8 bytes), then the rest. */
const decode = (text) => Buffer.from(Buffer.from(text, "base64").toString().split("\n")[1], "base64");

const key = decode(readFileSync(here("../crates/tauri-plugin-updater/update.pub"), "utf8"));
const publicKey = createPublicKey({
  key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), key.subarray(10)]),
  format: "der",
  type: "spki",
});

// Our count as semver's build metadata: a "-2" would mean "before 0.3.46".
const full = `${version}+${release}`;
const platforms = {};
for (const [kind, extension] of [["appimage", "AppImage"], ["deb", "deb"], ["rpm", "rpm"], ["pacman", "pkg.tar.zst"]]) {
  const name = `lazypoe2-${version}-${release}-x86_64.${extension}`;
  const file = join(folder, name);
  execFileSync(here("../../node_modules/.bin/tauri"), ["signer", "sign", "--app-version", full, file], { stdio: ["ignore", "ignore", "inherit"] });
  const signature = readFileSync(`${file}.sig`, "utf8").trim();
  rmSync(`${file}.sig`);
  // As the app will check it: signed with another key, no installed copy would take the update.
  const hash = createHash("blake2b512").update(readFileSync(file)).digest();
  if (!verify(null, hash, publicKey, decode(signature).subarray(10))) {
    throw new Error(`${name}: the signature isn't by the key in update.pub.`);
  }
  platforms[`linux-x86_64-${kind}`] = {
    signature,
    url: `https://github.com/phillipo6/LazyPoe2/releases/download/${tag}/${name}`,
  };
}
writeFileSync(join(folder, "latest.json"), `${JSON.stringify({ version: full, pub_date: new Date().toISOString(), platforms }, null, 2)}\n`);
console.log(`latest.json: ${full}, ${Object.keys(platforms).join(", ")}`);
