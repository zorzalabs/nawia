import { expect, test } from "@playwright/test";
import { code, examples, link, open, output, programs, ready, run } from "./helpers";

for (const example of examples()) {
  test(`the example ${example.name} prints what the CLI prints`, async ({ page }) => {
    await open(page, example.source);
    const result = await run(page);
    expect(result.stderr).toBe("");
    expect(result.stdout).toBe(example.out);
    expect(result.status).toMatch(/^Finished/);
  });

  test(`the interpreter runs the example ${example.name}`, async ({ page }) => {
    await open(page, example.source, "?engine=interpreter");
    const result = await run(page);
    expect(result.stderr).toBe("");
    expect(result.stdout).toBe(example.out);
    await expect(page.locator("#status")).toHaveText(/^Finished/);
  });
}

for (const program of programs()) {
  for (const engine of ["compiled", "interpreter"]) {
    test(`${program.name} shows the output and errors of the CLI (${engine})`, async ({ page }) => {
      await open(page, program.source, engine === "interpreter" ? "?engine=interpreter" : "");
      const result = await run(page);
      expect(result.stdout).toBe(program.stdout);
      expect(result.stderr).toBe(program.stderr);
    });
  }
}

test("the examples can be picked from the list", async ({ page }) => {
  await page.goto("./");
  await ready(page);
  const [first] = examples();
  await page.locator("#example").selectOption(first.name);
  expect(await code(page)).toBe(first.source);
  const result = await run(page);
  expect(result.stdout).toBe(first.out);
});

const MISTAKES = `fn main() {
  let x: Int = "hello"
  print(totl)
}
`;

test("a mistake gets a squiggle at its place, and its full message", async ({ page }) => {
  await open(page, MISTAKES);
  const errors = page.locator(".cm-lintRange-error");
  await expect(errors).toHaveCount(2);
  await expect(errors.nth(0)).toHaveText('"hello"');
  await expect(errors.nth(1)).toHaveText("totl");
  // The other place that explains the first mistake.
  await expect(page.locator(".cm-nawia-other")).toHaveText("Int");

  // Every line of each message, with its help, and not only the first line.
  const messages = page.locator("#messages > li");
  await expect(messages).toHaveCount(2);
  await expect(page.locator("#summary")).toHaveText("2 errors");
  const first = messages.nth(0);
  await expect(first).toContainText("error[E0301]: this should be an Int, but it is a String");
  await expect(first).toContainText("the type Int is written here");
  await expect(first.locator(".m-help")).toHaveText(["help:"]);
  await expect(first.locator(".m-other")).not.toHaveCount(0);
  await expect(messages.nth(1).locator(".m-help")).not.toHaveCount(0);
});

test("the message of a squiggle shows when the pointer rests on it", async ({ page }) => {
  await open(page, MISTAKES);
  await page.locator(".cm-lintRange-error").nth(1).hover();
  const tooltip = page.locator(".cm-tooltip-lint");
  await expect(tooltip).toContainText("there is nothing called `totl` here");
  await expect(tooltip.locator(".m-help")).not.toHaveCount(0);
});

test("a fix from a help line can be applied", async ({ page }) => {
  await open(page, "fn main() {\n  let unused = 1\n}\n");
  await page.locator(".cm-lintRange-warning").hover();
  await page.locator(".cm-diagnosticAction").first().click();
  expect(await code(page)).toBe("fn main() {\n  let _unused = 1\n}\n");
  await expect(page.locator("#summary")).toHaveText("No mistakes found");
});

test("clicking a message selects its place in the code", async ({ page }) => {
  await open(page, MISTAKES);
  await page.locator("#messages > li").nth(1).click();
  const selected = await page.evaluate(() => window.getSelection()?.toString());
  expect(selected).toBe("totl");
});

test("a program with mistakes doesn't run", async ({ page }) => {
  await open(page, MISTAKES);
  const result = await run(page);
  expect(result.stdout).toBe("");
  expect(result.stderr).toContain("error[E0301]");
  await expect(page.locator("#status")).toHaveText("The program has mistakes, so it can't run yet.");
});

test("Format tidies the code, and leaves broken code alone", async ({ page }) => {
  // What `nawia fmt` makes of it.
  await open(page, "fn main(){let x=1\nprint(x+2)}");
  await page.locator("#format").click();
  expect(await code(page)).toBe("fn main() {\n  let x = 1\n  print(x + 2)\n}\n");
  await open(page, "fn main( {");
  await page.locator("#format").click();
  expect(await code(page)).toBe("fn main( {");
  await expect(page.locator("#status")).toContainText("Fix the mistakes first");
});

test("a share link brings the code back", async ({ page, context, browserName }) => {
  if (browserName === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const source = 'fn main() {\n  print("shared: zażółć 👩‍🚀")\n}\n';
  await open(page, source);
  await page.locator("#share").click();
  await expect(page.locator("#share")).toHaveText(/^Link/);
  const url = page.url();
  expect(url).toContain("#code=");

  const other = await context.newPage();
  await other.goto(url);
  await ready(other);
  expect(await code(other)).toBe(source);
  expect((await run(other)).stdout).toBe("shared: zażółć 👩‍🚀\n");
});

test("broken and huge share links don't break the page", async ({ page }) => {
  const cases: [string, string][] = [
    ["code=%%%not-base64", "This link is broken"],
    // Cut short, as a chat app might do.
    [(await link("fn main() {\n  print(1)\n}\n")).slice(0, 12), "This link is broken"],
    ["code=" + "A".repeat(300_000), "This link is too long to be read."],
    // A small link that unpacks to far too much code.
    [await link("// " + "a".repeat(3_000_000)), "The code in this link is too long to be shown."],
  ];
  for (const [hash, note] of cases) {
    // As a new page, and pasted into the address of a page that is open.
    await page.goto("about:blank");
    await page.goto(`./#${hash}`);
    await ready(page);
    await expect(page.locator("#output")).toContainText(note);
    await page.evaluate(() => (location.hash = ""));
    await page.evaluate((hash) => (location.hash = hash), hash);
    await expect(page.locator("#output")).toContainText(note);
    // The page still works.
    await page.locator("#example").selectOption("fizzbuzz");
    const result = await run(page);
    expect(result.stdout).toContain("FizzBuzz");
  }
});

test("an endless loop can be stopped", async ({ page }) => {
  await open(page, "fn main() {\n  var n = 0\n  while true {\n    n += 1\n  }\n}\n");
  await page.locator("#run").click();
  await expect(page.locator("#status")).toHaveText("Running");
  await page.waitForTimeout(500);
  await page.locator("#stop").click();
  await expect(page.locator("#status")).toHaveText("Stopped");
  await expect(page.locator("#run")).toBeEnabled();
  await expect(page.locator("#stop")).toBeDisabled();
  // The page is still usable.
  await open(page, 'fn main() {\n  print("again")\n}\n');
  expect((await run(page)).stdout).toBe("again\n");
});

test("an endless loop in the interpreter can be stopped with Escape", async ({ page }) => {
  await open(page, "fn main() {\n  while true {\n  }\n}\n", "?engine=interpreter");
  await page.locator("#run").click();
  await expect(page.locator("#status")).toHaveText("Running in the interpreter");
  await page.locator(".cm-content").click();
  await page.keyboard.press("Escape");
  await expect(page.locator("#status")).toHaveText("Stopped");
});

test("endless output stops by itself", async ({ page }) => {
  await open(page, 'fn main() {\n  while true {\n    print("again and again")\n  }\n}\n');
  const result = await run(page);
  expect(result.stdout.length).toBe(1_000_000);
  await expect(page.locator("#output .note")).toContainText("longer than a million characters");
});

const DEEP = `fn main() {
  print(start())
}

fn start() -> Int {
  down(100000000)
}

fn down(n: Int) -> Int {
  if n == 0 { 0 } else { 1 + down(n - 1) }
}
`;

/// What `nawia run --wasm` prints for DEEP.
const TOO_DEEP = `panic: calls are nested too deeply

  main.nwa:9:4

  9 | fn down(n: Int) -> Int {
    |    ^^^^ the program was in this function

  Most often this means that a function calls itself again and again. It needs
  a case where it stops.
`;

test("calls nested too deeply end with the panic of Nawia, at the right function", async ({
  page,
}) => {
  await open(page, DEEP);
  const result = await run(page);
  expect(result.stdout).toBe("");
  expect(result.stderr).toBe(TOO_DEEP);
  await expect(page.locator("#status")).toHaveText(/^Stopped by a panic/);
});

test("the interpreter says the same about calls nested too deeply", async ({ page }) => {
  await open(page, DEEP, "?engine=interpreter");
  const result = await run(page);
  expect(result.stderr).toMatch(/^panic: calls are nested too deeply\n/);
  expect(result.stderr).toContain("down(n - 1)");
  await expect(page.locator("#status")).toHaveText(/^Stopped by a panic/);
});

test("the theme can be switched, and is kept", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("./");
  await ready(page);
  await expect(page.locator("#theme")).toHaveText("Dark");
  await page.locator("#theme").click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.reload();
  await ready(page);
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.locator("#theme")).toHaveText("Light");
});

test("the code is kept as a draft", async ({ page }) => {
  await page.goto("./");
  await ready(page);
  await page.locator(".cm-content").click();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type('fn main() { print("draft") }');
  await page.waitForTimeout(100);
  await page.goto("./");
  await ready(page);
  expect(await code(page)).toContain('print("draft")');
});

test("on a phone, everything fits the width", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 740 });
  await open(page, MISTAKES);
  const width = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(width).toBeLessThanOrEqual(375);
  // The messages are wrapped for the narrow screen.
  await expect(page.locator("#messages")).toContainText("help:");
});

test("Ctrl+Enter runs the program", async ({ page }) => {
  await open(page, 'fn main() {\n  print("key")\n}\n');
  await page.locator(".cm-content").click();
  await page.keyboard.press("ControlOrMeta+Enter");
  await expect(page.locator("#status")).toHaveText(/^Finished/);
  expect((await output(page)).stdout).toBe("key\n");
});

test("a new line starts below the code it belongs to", async ({ page }) => {
  await open(page, "");
  await page.locator(".cm-content").click();
  // The editor adds the closing brackets by itself.
  await page.keyboard.type("fn main() {\nfor n in [\n1,\n2");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("End");
  await page.keyboard.type(" {\nprint(n)\n");
  expect(await code(page)).toBe(
    "fn main() {\n  for n in [\n    1,\n    2\n  ] {\n    print(n)\n    \n  }\n}",
  );
  // A closing bracket on a line of its own moves back.
  await open(page, "fn main() {\n  if true {\n    print(1)\n    \n}\n");
  await page.locator(".cm-line").nth(3).click();
  await page.keyboard.press("End");
  await page.keyboard.type("}");
  expect(await code(page)).toBe("fn main() {\n  if true {\n    print(1)\n  }\n}\n");
});
