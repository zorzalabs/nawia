import { expect, test } from "@playwright/test";
import { code, lesson, lessonNames, link, open, ready, run } from "./helpers";

for (const name of lessonNames) {
  test(`the lesson ${name} runs, and its mistake gets its message`, async ({ page }) => {
    const { code: right, mistake, stdout, stderr } = lesson(name);
    await page.goto(`./#tour=${name}`);
    await ready(page);
    expect(await code(page)).toBe(right);
    await expect(page.locator("#lesson-list")).toHaveValue(name);
    await expect(page.locator("#summary")).toHaveText("No mistakes found");
    expect((await run(page)).stdout).toBe(stdout);

    await page.locator("#mistake").click();
    expect(await code(page)).toBe(mistake);
    expect((await run(page)).stderr).toBe(stderr);
    if (!stderr.startsWith("panic")) {
      await expect(page.locator("#messages > li")).toHaveCount(1);
      await expect(page.locator("#messages .m-help").first()).toHaveText("help:");
      // Where the compiler knows the fix, one click is enough.
      const fix = page.locator("#messages .fix").first();
      if ((await fix.count()) > 0) {
        await fix.click();
        await expect(page.locator("#summary")).toHaveText("No mistakes found");
      }
    }
    if ((await code(page)) !== right) await page.locator("#mistake").click();
    expect(await code(page)).toBe(right);
    await expect(page.locator("#mistake")).toHaveText("Make the mistake");
  });
}

test("the tour goes from the first lesson to the last, and back to the own program", async ({
  page,
}) => {
  const own = 'fn main() {\n  print("mine")\n}\n';
  await open(page, own);
  await page.locator("#tour").click();
  const seen: string[] = [];
  await expect(page.locator("#lesson-back")).toBeDisabled();
  for (;;) {
    seen.push(await page.locator("#lesson-list").inputValue());
    expect(page.url()).toContain(`#tour=${seen.at(-1)}`);
    const next = page.locator("#lesson-next");
    const last = (await next.textContent()) === "Finish";
    await next.click();
    if (last) break;
  }
  // Every program in the folder is a lesson, and none comes twice.
  expect([...seen].sort()).toEqual([...lessonNames].sort());
  expect(await page.locator("#tour").getAttribute("title")).toContain(`${seen.length} short lessons`);
  await expect(page.locator("#lesson")).toBeHidden();
  expect(await code(page)).toBe(own);
});

test("the back button of the browser goes to the lesson before", async ({ page }) => {
  await page.goto("./#tour");
  await ready(page);
  await page.locator("#lesson-next").click();
  await expect(page.locator("#lesson-list")).toHaveValue("variables");
  await page.goBack();
  await expect(page.locator("#lesson-list")).toHaveValue("hello");
  expect(await code(page)).toBe(lesson("hello").code);
});

test("an example or a shared link ends the tour", async ({ page }) => {
  await page.goto("./#tour=maps");
  await ready(page);
  await page.locator("#example").selectOption("fizzbuzz");
  await expect(page.locator("#lesson")).toBeHidden();
  await page.locator("#tour").click();
  await expect(page.locator("#lesson")).toBeVisible();
  const shared = 'fn main() {\n  print("shared")\n}\n';
  await page.evaluate((hash) => (location.hash = hash), await link(shared));
  await expect(page.locator("#lesson")).toBeHidden();
  expect(await code(page)).toBe(shared);
});

test("a lesson fits the width of a phone", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 740 });
  await page.goto("./#tour=enums");
  await ready(page);
  await page.locator("#mistake").click();
  await expect(page.locator("#messages .fix")).toBeVisible();
  const width = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(width).toBeLessThanOrEqual(375);
});
