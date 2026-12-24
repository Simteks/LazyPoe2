// Upstream's build, with web/reader.ts in the place of src/wealth/reader.ts.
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

export default defineConfig((env) =>
  mergeConfig(upstream(env), { root: path(".."), plugins: [standIn()] }),
);
