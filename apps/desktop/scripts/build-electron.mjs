import { build } from "esbuild";
import { rm } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const pathOf = (relative) => fileURLToPath(new URL(relative, import.meta.url));

await rm(new URL("../dist-electron", import.meta.url), { recursive: true, force: true });

await Promise.all([
  build({
    entryPoints: [pathOf("../electron/main.ts")],
    outfile: pathOf("../dist-electron/main.mjs"),
    bundle: true,
    platform: "node",
    format: "esm",
    target: "node22",
    external: ["electron"],
    sourcemap: false,
  }),
  build({
    entryPoints: [pathOf("../electron/preload.ts")],
    outfile: pathOf("../dist-electron/preload.cjs"),
    bundle: true,
    platform: "node",
    format: "cjs",
    target: "node22",
    external: ["electron"],
    sourcemap: false,
  }),
]);
