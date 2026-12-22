import { expect, test } from "@playwright/test";

// The full check: 100 million cycles that become garbage. It prints what it
// found, so the results of each browser can be read in the log of CI.
test("the WebAssembly GC check passes", async ({ page, browserName }) => {
  test.setTimeout(300_000);
  await page.goto("./gc-check.html?start");
  await expect(page.locator("body")).toHaveAttribute("data-result", /./, { timeout: 280_000 });
  const details = await page.locator("#details").textContent();
  console.log(`WebAssembly GC check in ${browserName} ${page.context().browser()?.version()}:\n${details}`);
  await expect(page.locator("#verdict")).toHaveText("Passed");
  await expect(page.locator("#rows tr.pass")).toHaveCount(4);
});
