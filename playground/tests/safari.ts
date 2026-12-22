// Runs the main checks in the real Safari, which Playwright can't drive: its
// WebKit is a build of its own. This talks WebDriver to `safaridriver` with
// plain HTTP. It needs a Mac where "Allow Remote Automation" is on in
// Safari's Develop menu, and the built page served by `npm run preview`.
//
//   node tests/safari.ts

import { spawn } from "node:child_process";
import { examples, link, programs } from "./helpers.ts";

const PAGE = "http://localhost:4173/";
const DRIVER = "http://localhost:4445";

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

async function call(method: string, path: string, body?: unknown) {
  const response = await fetch(DRIVER + path, {
    method,
    headers: { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = (await response.json()) as { value: unknown };
  if (!response.ok) throw new Error(`${method} ${path}: ${JSON.stringify(json.value)}`);
  return json.value;
}

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

let session = "";

async function go(url: string) {
  await call("POST", `/session/${session}/url`, { url: "about:blank" });
  await call("POST", `/session/${session}/url`, { url });
}

async function js<T>(script: string, ...args: unknown[]): Promise<T> {
  return (await call("POST", `/session/${session}/execute/sync`, { script, args })) as T;
}

async function until<T>(script: string, timeout = 60_000): Promise<T> {
  const end = Date.now() + timeout;
  for (;;) {
    const value = await js<T>(script);
    if (value) return value;
    if (Date.now() > end) throw new Error(`waited too long for: ${script}`);
    await sleep(100);
  }
}

/// Opens the playground with this code, runs it and gives back the output.
async function run(source: string, query = "") {
  await go(`${PAGE}${query}#${await link(source)}`);
  await until("return document.body.dataset.ready === 'true'");
  await js("document.querySelector('#run').click()");
  await until("return !document.querySelector('#run').disabled", 120_000);
  return js<{ stdout: string; stderr: string; status: string }>(`
    let stdout = "", stderr = "";
    for (const node of document.querySelector("#output").childNodes) {
      if (node.nodeType === Node.TEXT_NODE) stdout += node.data;
      else if (node.classList && node.classList.contains("stderr")) stderr += node.textContent;
    }
    return { stdout, stderr, status: document.querySelector("#status").textContent };
  `);
}

let failures = 0;
function check(name: string, ok: boolean, detail = "") {
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok || detail === "" ? "" : `\n${detail}`}`);
  if (!ok) failures += 1;
}

async function main() {
  const driver = spawn("safaridriver", ["--port", "4445"], { stdio: "inherit" });
  try {
    for (let tries = 0; ; tries++) {
      try {
        await fetch(`${DRIVER}/status`);
        break;
      } catch (error) {
        if (tries > 50) throw error;
        await sleep(100);
      }
    }
    const created = (await call("POST", "/session", {
      capabilities: { alwaysMatch: { browserName: "safari" } },
    })) as { sessionId: string; capabilities: { browserVersion: string } };
    session = created.sessionId;
    console.log(`Safari ${created.capabilities.browserVersion}`);

    for (const engine of ["", "?engine=interpreter"]) {
      for (const example of examples()) {
        const result = await run(example.source, engine);
        check(
          `${example.name} ${engine || "compiled"}`,
          result.stdout === example.out && result.stderr === "",
          result.stderr || result.stdout.slice(0, 300),
        );
      }
      for (const program of programs()) {
        const result = await run(program.source, engine);
        check(
          `${program.name} ${engine || "compiled"} shows what the CLI shows`,
          result.stdout === program.stdout && result.stderr === program.stderr,
          `${result.stdout}\n${result.stderr}`,
        );
      }
    }

    const deep = await run(DEEP);
    check(
      "calls nested too deeply point at `down`",
      deep.stderr.startsWith("panic: calls are nested too deeply\n\n  main.nwa:9:4\n"),
      deep.stderr,
    );
    const deeper = await run(DEEP, "?engine=interpreter");
    check(
      "the interpreter says the same",
      deeper.stderr.startsWith("panic: calls are nested too deeply\n"),
      deeper.stderr,
    );

    // A squiggle, and the message with its help line.
    await go(`${PAGE}#${await link('fn main() {\n  print(totl)\n}\n')}`);
    const squiggle = await until<string>(
      "const e = document.querySelector('.cm-lintRange-error'); return e && e.textContent",
    );
    check("a squiggle under the mistake", squiggle === "totl", squiggle);
    const help = await js<number>("return document.querySelectorAll('#messages .m-help').length");
    check("the message has its help line", help > 0);

    // An endless loop, stopped.
    await go(`${PAGE}#${await link("fn main() {\n  while true {\n  }\n}\n")}`);
    await until("return document.body.dataset.ready === 'true'");
    await js("document.querySelector('#run').click()");
    await sleep(1000);
    await js("document.querySelector('#stop').click()");
    const stopped = await js<string>("return document.querySelector('#status').textContent");
    check("an endless loop can be stopped", stopped === "Stopped", stopped);

    await go(`${PAGE}gc-check.html?start`);
    const verdict = await until<string>("return document.body.dataset.result", 300_000);
    const details = await js<string>("return document.querySelector('#details').textContent");
    console.log(details);
    check("the WebAssembly GC check", verdict === "pass");
  } finally {
    if (session !== "") await call("DELETE", `/session/${session}`).catch(() => {});
    driver.kill();
  }
  console.log(failures === 0 ? "All passed in Safari." : `${failures} failed in Safari.`);
  process.exitCode = failures === 0 ? 0 : 1;
}

await main();
