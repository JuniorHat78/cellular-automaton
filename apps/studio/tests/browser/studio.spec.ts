import { AxeBuilder } from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  const errors: string[] = [];
  (page as Page & { runtimeErrors?: string[] }).runtimeErrors = errors;
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto("/?renderer=canvas");
  await expect(page.locator("#renderer-status")).toContainText("Canvas 2D");
  await expect(page.locator("#population")).not.toHaveText("0");
  await expect(page.locator("#save-state")).toHaveText("Saved locally", { timeout: 10_000 });
});

test.afterEach(async ({ page }) => {
  expect((page as Page & { runtimeErrors?: string[] }).runtimeErrors ?? []).toEqual([]);
});

test("opens as a restrained precision playground", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce", colorScheme: "dark" });
  await expect(page.locator(".brand")).toContainText("Life");
  await expect(page.locator("#first-run-hint")).toContainText("Space");
  await expect(page.locator("#world-name")).toHaveText("Life sampler");
  await expect(page).toHaveScreenshot("studio-initial.png", {
    animations: "disabled",
    caret: "hide",
  });
  await page.locator("#new-world").click();
  await expect(page.locator("#new-world-dialog")).toBeVisible();
  await expect(page).toHaveScreenshot("studio-new-world.png", {
    animations: "disabled",
    caret: "hide",
  });
  await page.locator("#close-new-world").click();
});

test("plays exact generations and scrubs the retained timeline", async ({ page }) => {
  await page.locator("#play").click();
  await expect.poll(() => generation(page)).toBeGreaterThan(2n);
  await page.locator("#play").click();
  const pausedAt = await generation(page);
  await expect(page.locator("#timeline")).not.toHaveAttribute("max", "0");
  await page.locator("#timeline").evaluate((element: HTMLInputElement) => {
    element.value = "0";
    element.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await expect.poll(() => generation(page)).toBeLessThan(pausedAt);
  await page.locator("#timeline").evaluate((element: HTMLInputElement) => {
    element.value = element.max;
    element.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await expect.poll(() => generation(page)).toBe(pausedAt);
});

test("draws, stamps, autosaves, and restores locally", async ({ page }) => {
  const timelineBefore = await page.locator("#timeline").getAttribute("max");
  const world = page.locator("#world");
  const bounds = await world.boundingBox();
  if (!bounds) throw new Error("world canvas was not visible");
  await page.mouse.click(bounds.x + 38, bounds.y + 41);
  await expect.poll(async () => page.locator("#timeline").getAttribute("max")).not.toBe(timelineBefore);
  await page.getByRole("button", { name: "Stamp a pattern" }).click();
  await page.getByRole("button", { name: "Use Acorn as stamp" }).click();
  await page.mouse.click(bounds.x + bounds.width * 0.72, bounds.y + bounds.height * 0.35);
  await expect(page.locator("#save-state")).toHaveText("Saved locally", { timeout: 10_000 });
  const population = await page.locator("#population").textContent();
  await page.reload();
  await expect(page.locator("#population")).toHaveText(population ?? "");
});

test("new, restart, and clear have one coherent lifecycle", async ({ page }) => {
  await page.locator("#new-world").click();
  await expect(page.locator("#new-world-dialog")).toBeVisible();
  await page.getByRole("button", { name: "Start Acorn" }).click();
  await expect(page.locator("#new-world-dialog")).toBeHidden();
  await expect(page.locator("#world-name")).toHaveText("Acorn");
  await expect(page.locator("#population")).toHaveText("7");
  await expect.poll(() => generation(page)).toBe(0n);

  await page.locator("#play").click();
  await expect.poll(() => generation(page)).toBeGreaterThan(4n);
  await page.locator("#restart").click();
  await expect.poll(() => generation(page)).toBe(0n);
  await expect(page.locator("#population")).toHaveText("7");
  await expect(page.locator("#world-name")).toHaveText("Acorn");

  await page.locator("#open-settings").click();
  await page.locator("#clear").click();
  await expect(page.locator("#population")).toHaveText("0");
  await expect(page.locator("#empty-state")).toBeVisible();
  await expect(page.locator(".toast").last()).toContainText("Restart restores Acorn");

  await page.locator("#empty-choose").click();
  await page.getByRole("button", { name: "Start Glider" }).click();
  await expect(page.locator("#population")).toHaveText("5");
  await expect(page.locator("#empty-state")).toBeHidden();
  await expect(page.locator("#world-name")).toHaveText("Glider");
});

test("opens and exports positioned RLE", async ({ page }) => {
  await page.locator("#file-input").setInputFiles({
    name: "far-glider.rle",
    mimeType: "text/plain",
    buffer: Buffer.from("#N far glider\n#P 9007199254740993 -7\nx = 3, y = 3, rule = B3/S23\nbob$2bo$3o!\n"),
  });
  await expect(page.locator("#population")).toHaveText("5");
  const download = page.waitForEvent("download");
  await page.locator("#open-settings").click();
  await page.locator("#export-rle").click();
  const path = await (await download).path();
  if (!path) throw new Error("RLE download had no path");
  const text = await import("node:fs/promises").then((fs) => fs.readFile(path, "utf8"));
  expect(text).toContain("#P 9007199254740993 -7");
  expect(text).toContain("rule = B3/S23");
});

test("cancels a disposable Hashlife jump without losing the committed world", async ({ page }) => {
  await page.getByRole("button", { name: "Random fill" }).click();
  await page.locator("#apply-random").click();
  await expect.poll(async () => Number((await page.locator("#population").textContent())?.replaceAll(",", ""))).toBeGreaterThan(100);
  const generationBefore = await generation(page);
  await page.locator("#generation").fill("1099511627776");
  await page.locator("#generation").press("Enter");
  await page.locator("#cancel-jump").click();
  await expect(page.locator("#jump-overlay")).toBeHidden();
  await expect(page.locator(".toast").last()).toContainText("Generation jump cancelled");
  await expect.poll(() => generation(page)).toBe(generationBefore);
});

test("has no automatically detectable accessibility violations", async ({ page }) => {
  const results = await new AxeBuilder({ page }).analyze();
  expect(results.violations).toEqual([]);
  await page.locator("#new-world").click();
  const dialogResults = await new AxeBuilder({ page }).include("#new-world-dialog").analyze();
  expect(dialogResults.violations).toEqual([]);
});

test("keyboard transport and tools remain operable", async ({ page }) => {
  await page.locator("#world").focus();
  await page.keyboard.press("Period");
  await expect.poll(() => generation(page)).toBe(1n);
  await page.keyboard.press("e");
  await expect(page.getByRole("button", { name: "Erase cells" })).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("s");
  await expect(page.getByRole("button", { name: "Select cells" })).toHaveAttribute("aria-pressed", "true");
});

async function generation(page: Page): Promise<bigint> {
  return BigInt((await page.locator("#generation").inputValue()).replaceAll(",", ""));
}
