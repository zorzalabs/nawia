// Checks that this browser runs what the compiler makes, with a program that
// stresses WebAssembly GC. It runs in the same worker as the playground. The
// page works out the right answers itself, so a wrong one can't hide.
//
// `?rounds=N` changes the size. The default makes 100 million cycles of
// three objects each.

import init, { build } from "../pkg/nawia_wasm.js";
import type { Job, Report } from "./protocol";
import program from "./gc-check.nwa?raw";
import "./style.css";

const rounds = Math.max(1, Number(new URLSearchParams(location.search).get("rounds")) || 2_000_000);
const MODULO = 1_000_000_007;

/// The answers the program must print, computed in the same way.
function expected(rounds: number): [string, number][] {
  const area = [
    (i: number) => 3 * (i % 7) * (i % 7),
    (i: number) => (i % 5) * (i % 5),
    (i: number) => (i % 3) * (i % 4),
  ];
  let shapes = 0;
  let x = 1;
  let strings = 0;
  for (let i = 0; i < rounds; i++) {
    shapes = (shapes + area[i % 3](i)) % MODULO;
    x = i % 3 === 0 ? x + 1 : i % 3 === 1 ? (x * 3) % 1_000_003 : x - 2;
    strings = (strings + 7 + String(i).length + 2 * (i % 4)) % MODULO;
  }
  // Round i adds what the closure of the round before gives; the first adds 2.
  let cycles = 2;
  for (let i = 1; i < rounds * 50; i++) cycles = (cycles + 2 + ((i - 1) % 10)) % MODULO;
  cycles = (cycles + 2 + ((rounds * 50 - 1) % 10)) % MODULO;
  return [
    ["shapes", shapes],
    ["closures", x],
    ["strings", strings],
    ["cycles", cycles],
  ];
}

const PARTS: Record<string, string> = {
  shapes: "Enum variants as subtypes",
  closures: "Closures through typed references",
  strings: "Strings as byte arrays",
  cycles: "Garbage in cycles",
};

const rows = document.getElementById("rows")!;
const verdict = document.getElementById("verdict")!;
const details = document.getElementById("details")!;
const start = document.getElementById("start") as HTMLButtonElement;

function row(cells: string[], kind = "") {
  const tr = document.createElement("tr");
  tr.className = kind;
  for (const text of cells) {
    const td = document.createElement("td");
    td.textContent = text;
    tr.append(td);
  }
  rows.append(tr);
}

async function check() {
  start.disabled = true;
  rows.replaceChildren();
  details.textContent = "";
  verdict.textContent = "Compiling";
  const source = program.replace("let rounds = 1000", `let rounds = ${rounds}`);
  const result = build(source);
  const module = result.module;
  const messages = result.messages;
  const tooDeep = result.tooDeep;
  result.free();
  if (module === undefined) return finish(false, `The program did not compile:\n${messages}`);
  if (!WebAssembly.validate(module as BufferSource)) {
    return finish(false, "This browser can't load the module, so it has no WebAssembly GC.");
  }

  verdict.textContent = "Running";
  const began = performance.now();
  let out = "";
  let err = "";
  const code = await new Promise<number>((resolve) => {
    const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    worker.onmessage = (event: MessageEvent<Report>) => {
      const report = event.data;
      if (report.type === "out") out += report.text;
      else if (report.type === "err") err += report.text;
      else if (report.type === "end") {
        worker.terminate();
        resolve(report.code);
      }
    };
    worker.onerror = (event) => {
      err += `The worker failed: ${event.message}\n`;
      worker.terminate();
      resolve(-1);
    };
    const job: Job = { engine: "compiled", module, tooDeep };
    worker.postMessage(job, [module.buffer]);
  });
  const seconds = (performance.now() - began) / 1000;

  const got = new Map(
    out
      .trim()
      .split("\n")
      .map((line) => line.split(" ") as [string, string]),
  );
  let passed = code === 0;
  for (const [name, want] of expected(rounds)) {
    const have = got.get(name) ?? "nothing";
    const ok = have === String(want);
    passed &&= ok;
    row([PARTS[name], String(want), have, ok ? "passed" : "failed"], ok ? "pass" : "fail");
  }
  const lines = [
    `Browser: ${navigator.userAgent}`,
    `Rounds: ${rounds}, so ${rounds * 50} cycles of 3 objects that become garbage at once`,
    `Time: ${seconds.toFixed(1)} s`,
  ];
  // Only Chrome tells how big its heap may get.
  const memory = (performance as unknown as { memory?: { jsHeapSizeLimit: number } }).memory;
  if (memory !== undefined) {
    lines.push(`Heap limit of this page: ${(memory.jsHeapSizeLimit / 2 ** 30).toFixed(1)} GB`);
  }
  if (code !== 0) lines.push(`Exit code: ${code}`);
  if (err !== "") lines.push(err);
  finish(passed, lines.join("\n"));
}

function finish(passed: boolean, text: string) {
  verdict.textContent = passed ? "Passed" : "Failed";
  verdict.dataset.kind = passed ? "pass" : "fail";
  details.textContent = text;
  document.body.dataset.result = passed ? "pass" : "fail";
  start.disabled = false;
}

start.addEventListener("click", check);
init().then(
  () => {
    start.disabled = false;
    // Opened by a test, the check starts by itself.
    if (new URLSearchParams(location.search).has("start")) check();
  },
  (error) => finish(false, `The compiler could not be loaded: ${error}`),
);
