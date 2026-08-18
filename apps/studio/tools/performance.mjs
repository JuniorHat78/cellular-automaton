import { spawnSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const result = spawnSync(
  process.execPath,
  [join(root, "node_modules", "@playwright", "test", "cli.js"), "test", "--project=firefox-webgpu"],
  {
    cwd: root,
    env: { ...process.env, LIFE_STUDIO_PERFORMANCE: "1" },
    stdio: "inherit",
  },
);
process.exit(result.status ?? 1);
