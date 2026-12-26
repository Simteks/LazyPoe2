// Upstream's build, with web/reader.ts in the place of src/wealth/reader.ts, and the mod data made
// smaller by web/compact.ts before it is saved.
import { fileURLToPath } from "node:url";
import { defineConfig, mergeConfig, type Plugin } from "vite";
import upstream from "../vite.config";

const path = (relative: string) => fileURLToPath(new URL(relative, import.meta.url));
const THEIRS = path("../src/wealth/reader.ts");
const OURS = path("./web/reader.ts");

function standIn(): Plugin {
  let used = false;
  return {
    name: "linux-stand-in",
    enforce: "pre",
    async resolveId(source, importer, options) {
      if (!importer || importer === OURS || !/(^|\/)reader(\.ts)?$/.test(source)) return null;
      const found = await this.resolve(source, importer, { ...options, skipSelf: true });
      if (found?.id !== THEIRS) return null;
      used = true;
      return OURS;
    },
    buildEnd(error) {
      if (!error && this.meta.watchMode === false && !used) this.error("src/wealth/reader.ts isn't used any more: see linux/web/reader.ts");
    },
  };
}

const MOD_DATA = path("../src/mod-data.ts");
const SAVE = "localStorage.setItem(STORAGE_KEY, JSON.stringify(remote))";

function compactModData(): Plugin {
  return {
    name: "linux-compact-mod-data",
    enforce: "pre",
    transform(code, id) {
      if (id !== MOD_DATA) return null;
      if (code.split(SAVE).length !== 2) this.error("src/mod-data.ts saves the mod data in another way: see linux/web/compact.ts");
      const saved = code.replace(SAVE, "localStorage.setItem(STORAGE_KEY, compactJson(JSON.stringify(remote)))");
      return { code: `${saved}\nimport { compactJson } from ${JSON.stringify(path("./web/compact.ts"))};\n`, map: null };
    },
  };
}

export default defineConfig((env) =>
  mergeConfig(upstream(env), { root: path(".."), plugins: [standIn(), compactModData()] }),
);
