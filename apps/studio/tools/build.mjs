import { cp, mkdir, rm, stat } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const dist = join(root, "dist");
const wasmSource = resolve(
  process.env.LIFE_WASM_DIR ?? join(root, "..", "..", "target", "wasm-bindgen"),
);

await rm(dist, { recursive: true, force: true });
await mkdir(dist, { recursive: true });

for (const config of ["tsconfig.json", "tsconfig.worker.json"]) {
  const result = spawnSync(
    process.execPath,
    [join(root, "node_modules", "typescript", "bin", "tsc"), "-p", config],
    { cwd: root, stdio: "inherit" },
  );
  if (result.status !== 0) process.exit(result.status ?? 1);
}

await cp(join(root, "public"), dist, { recursive: true });
await mkdir(join(dist, "js", "wasm"), { recursive: true });
try {
  await stat(join(wasmSource, "life_wasm.js"));
} catch {
  throw new Error(
    `Missing wasm-bindgen output at ${wasmSource}. Build the Rust WASM package first.`,
  );
}
await cp(wasmSource, join(dist, "js", "wasm"), { recursive: true });
