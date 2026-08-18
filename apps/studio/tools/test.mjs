import { readdir, rm } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const output = join(root, ".studio-test");
await rm(output, { recursive: true, force: true });

const compile = spawnSync(
  process.execPath,
  [join(root, "node_modules", "typescript", "bin", "tsc"), "-p", "tsconfig.test.json"],
  { cwd: root, stdio: "inherit" },
);
if (compile.status !== 0) process.exit(compile.status ?? 1);

const testDirectory = join(output, "tests");
const testFiles = (await readdir(testDirectory))
  .filter((name) => name.endsWith(".test.js"))
  .map((name) => join(testDirectory, name));
const test = spawnSync(process.execPath, ["--test", "--test-isolation=none", ...testFiles], {
  cwd: root,
  stdio: "inherit",
});
await rm(output, { recursive: true, force: true });
process.exit(test.status ?? 1);
