// Upstream's build, with web/reader.ts in the place of src/wealth/reader.ts, and web/compact.ts started
// with the app. Both only make something better: when upstream's code no longer has their place, the build
// says so and goes on without them.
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
      if (!error && this.meta.watchMode === false && !used) this.warn("src/wealth/reader.ts isn't used any more: upstream's reading alone is, see linux/web/reader.ts");
    },
  };
}

const APP = path("../src/main.ts");

function compactModData(): Plugin {
  let used = false;
  return {
    name: "linux-compact-mod-data",
    enforce: "pre",
    transform(code, id) {
      if (id !== APP) return null;
      used = true;
      return { code: `${code}\nimport { compactStorage } from ${JSON.stringify(path("./web/compact.ts"))};\ncompactStorage(localStorage);\n`, map: null };
    },
    buildEnd(error) {
      if (!error && this.meta.watchMode === false && !used) this.warn("src/main.ts isn't the app's start any more: newer mod data isn't kept, see linux/web/compact.ts");
    },
  };
}

export default defineConfig((env) =>
  mergeConfig(upstream(env), { root: path(".."), plugins: [standIn(), compactModData()] }),
);
