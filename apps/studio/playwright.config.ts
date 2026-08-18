import { defineConfig, devices } from "@playwright/test";
import path from "node:path";
import { fileURLToPath } from "node:url";

const directory = path.dirname(fileURLToPath(import.meta.url));
const performanceRun = process.env.LIFE_STUDIO_PERFORMANCE === "1";

export default defineConfig({
  testDir: "./tests/browser",
  testIgnore: performanceRun ? [] : "**/performance.spec.ts",
  fullyParallel: false,
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  workers: 1,
  timeout: 45_000,
  expect: { timeout: 8_000, toHaveScreenshot: { maxDiffPixelRatio: 0.006 } },
  outputDir: "test-results",
  snapshotPathTemplate: "{testDir}/__screenshots__/{arg}-{projectName}-{platform}{ext}",
  reporter: process.env.CI
    ? [["line"], ["html", { outputFolder: "playwright-report", open: "never" }]]
    : "list",
  use: {
    baseURL: "http://127.0.0.1:4173",
    locale: "en-US",
    timezoneId: "UTC",
    colorScheme: "dark",
    viewport: { width: 1440, height: 900 },
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "retain-on-failure",
  },
  projects: [
    {
      name: "firefox-canvas",
      use: { ...devices["Desktop Firefox"] },
      testIgnore: ["**/webgpu.spec.ts", "**/performance.spec.ts"],
    },
    {
      name: "firefox-webgpu",
      use: {
        ...devices["Desktop Firefox"],
        launchOptions: {
          firefoxUserPrefs: {
            "dom.webgpu.enabled": true,
            "gfx.webgpu.force-enabled": true,
          },
        },
      },
      testMatch: performanceRun ? "**/performance.spec.ts" : "**/webgpu.spec.ts",
    },
  ],
  webServer: {
    command: "cargo run -p life-studio-host -- --directory apps/studio/dist --no-open --stay-open --port 4173",
    cwd: path.resolve(directory, "../.."),
    url: "http://127.0.0.1:4173/__health",
    timeout: 120_000,
    reuseExistingServer: !process.env.CI,
  },
});
