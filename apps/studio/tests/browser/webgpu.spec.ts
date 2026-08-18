import { expect, test } from "@playwright/test";

test("uses WebGPU when available and otherwise degrades cleanly", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto("/");
  await expect(page.locator("#population")).not.toHaveText("0");
  await expect(page.locator("#renderer-status")).toContainText(/WebGPU|Canvas 2D/);
  const renderer = (await page.locator("#renderer-status").textContent())?.trim();
  await test.info().attach("renderer.txt", { body: renderer ?? "unknown", contentType: "text/plain" });
  expect(errors).toEqual([]);
});
