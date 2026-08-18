import { expect, test } from "@playwright/test";

test("loads and navigates a million-cell world", async ({ page }) => {
  test.setTimeout(180_000);
  await page.goto("/");
  await expect(page.locator("#population")).not.toHaveText("0");
  const body = Array.from({ length: 1_000 }, () => "1000o").join("$") + "!";
  const rle = `#N million-cell square\n#P -500 -500\nx = 1000, y = 1000, rule = B3/S23\n${body}`;
  const started = Date.now();
  await page.locator("#file-input").setInputFiles({
    name: "million.rle",
    mimeType: "text/plain",
    buffer: Buffer.from(rle),
  });
  await expect(page.locator("#population")).toHaveText("1,000,000", { timeout: 120_000 });
  const loadedMs = Date.now() - started;
  await page.locator("#frame-world").click();
  const world = page.locator("#world");
  const bounds = await world.boundingBox();
  if (!bounds) throw new Error("world canvas was not visible");
  await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2);
  await page.mouse.wheel(0, -400);
  await page.mouse.down({ button: "middle" });
  await page.mouse.move(bounds.x + bounds.width / 2 + 120, bounds.y + bounds.height / 2 + 60, { steps: 8 });
  await page.mouse.up({ button: "middle" });
  await expect(page.locator("#frame-world")).toBeEnabled();
  const renderer = (await page.locator("#renderer-status").textContent())?.trim() ?? "unknown";
  await test.info().attach("million-cell-metrics.json", {
    body: JSON.stringify({ loadedMs, renderer, population: 1_000_000 }, null, 2),
    contentType: "application/json",
  });
});
