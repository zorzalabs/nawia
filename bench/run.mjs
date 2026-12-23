// Measures how fast Nawia programs run, in each way of running them.
//
//   node bench/run.mjs                 every program
//   node bench/run.mjs text maps       only these
//   node bench/run.mjs --runs 10       best of 10 runs (5 if not given)
//   node bench/run.mjs --nawia PATH    measure this `nawia`, and build nothing
//
// Each program runs three ways:
//
//   interpreter   nawia run FILE
//   wasmtime      nawia run --wasm FILE, with compiling
//   V8            the module of `nawia build` in Node, which has the engine
//                 of Chrome
//
// A time is that of the whole process, start to end, and the best of the
// runs counts. What a program prints must be the same every way.
//
// The rule that this checks: a compiled program is never slower than the
// interpreter. If one is, the last column says so and the exit code is 1.
// Programs that take less than SHORT seconds everywhere are left out of the
// rule. There the time is that of starting up, and the interpreter starts
// fastest, since it has nothing to compile.
//
// A program can say that it is known to be slower, and why: with a comment
// that starts with "// Slower when compiled:" and goes on to the next line
// that is no comment. Then it doesn't count, and the reason is printed
// below the table.

import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, readdirSync, statSync } from "node:fs";
import { cpus } from "node:os";
import { basename, dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const SHORT = 0.05;
const KNOWN = "// Slower when compiled:";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const host = join(root, "crates/codegen/tests/run/host.mjs");
const modules = join(root, "target/bench");

const options = { runs: 5, nawia: null, names: [] };
const words = process.argv.slice(2);
while (words.length > 0) {
  const word = words.shift();
  if (word === "--runs") {
    options.runs = Number(words.shift());
  } else if (word === "--nawia") {
    options.nawia = words.shift();
  } else {
    options.names.push(word);
  }
}
if (!Number.isInteger(options.runs) || options.runs < 1) {
  stop("`--runs` takes a whole number, 1 or more");
}

function stop(message) {
  console.error(`error: ${message}`);
  process.exit(2);
}

/// Runs a command once. Gives the seconds it took and what it printed.
function run(command, args) {
  const start = process.hrtime.bigint();
  const result = spawnSync(command, args, { maxBuffer: 1 << 28 });
  const seconds = Number(process.hrtime.bigint() - start) / 1e9;
  if (result.error) {
    stop(`can't run ${command}: ${result.error.message}`);
  }
  if (result.status !== 0) {
    const shown = [command, ...args].join(" ");
    stop(`${shown} ended with ${result.status}\n${result.stderr}`);
  }
  return { seconds, output: result.stdout.toString() };
}

/// The best time of several runs.
function best(command, args) {
  let seconds = Infinity;
  let output = "";
  for (let count = 0; count < options.runs; count++) {
    const once = run(command, args);
    seconds = Math.min(seconds, once.seconds);
    output = once.output;
  }
  return { seconds, output };
}

let nawia = options.nawia;
if (nawia === null) {
  const build = spawnSync("cargo", ["build", "--release", "-p", "nawia"], {
    cwd: root,
    stdio: "inherit",
  });
  if (build.status !== 0) {
    stop("`cargo build --release -p nawia` failed");
  }
  nawia = join(root, "target/release/nawia");
}

const files = [];
for (const folder of ["bench/programs", "examples"]) {
  for (const name of readdirSync(join(root, folder)).sort()) {
    if (name.endsWith(".nwa")) {
      files.push(join(root, folder, name));
    }
  }
}
const wanted = files.filter((file) => {
  const name = basename(file, ".nwa");
  return options.names.length === 0 || options.names.includes(name);
});
if (wanted.length === 0) {
  stop(`no program is called ${options.names.join(" or ")}`);
}

/// Why a program is slower when compiled, if it says so itself.
function known(file) {
  const lines = readFileSync(file, "utf8").split("\n");
  const start = lines.findIndex((line) => line.startsWith(KNOWN));
  if (start < 0) {
    return null;
  }
  const reason = [lines[start].slice(KNOWN.length).trim()];
  for (const line of lines.slice(start + 1)) {
    if (!line.startsWith("//") || line.trim() === "//") {
      break;
    }
    reason.push(line.slice(2).trim());
  }
  return reason.join(" ");
}

mkdirSync(modules, { recursive: true });
const rows = [];
const reasons = [];
let slower = 0;
for (const file of wanted) {
  const name = basename(file, ".nwa");
  process.stderr.write(`${relative(root, file)}\n`);
  const module = join(modules, `${name}.wasm`);
  run(nawia, ["build", file, "-o", module]);
  const interpreter = best(nawia, ["run", file]);
  const wasmtime = best(nawia, ["run", "--wasm", file]);
  const v8 = best(process.execPath, [host, module]);
  for (const [way, compiled] of [["wasmtime", wasmtime], ["V8", v8]]) {
    if (compiled.output !== interpreter.output) {
      stop(`${name} prints something else in ${way} than in the interpreter`);
    }
  }
  // The slower engine decides, so a row is only as good as its worse side.
  const compiled = Math.max(wasmtime.seconds, v8.seconds);
  let verdict;
  if (Math.max(interpreter.seconds, compiled) < SHORT) {
    verdict = "too short to say";
  } else if (compiled > interpreter.seconds) {
    const times = `${(compiled / interpreter.seconds).toFixed(1)} times slower`;
    const reason = known(file);
    if (reason === null) {
      verdict = `**${times}**`;
      slower += 1;
    } else {
      verdict = `${times}, as known`;
      reasons.push(`${name}: ${reason}`);
    }
  } else {
    verdict = `${(interpreter.seconds / compiled).toFixed(1)} times faster`;
  }
  rows.push([
    relative(root, file).replace(/^bench\/programs\//, ""),
    `${interpreter.seconds.toFixed(3)} s`,
    `${wasmtime.seconds.toFixed(3)} s`,
    `${v8.seconds.toFixed(3)} s`,
    verdict,
    `${(statSync(module).size / 1024).toFixed(1)} KB`,
  ]);
}

const header = [
  "Program",
  "Interpreter",
  "wasmtime",
  "V8",
  "Compiled is at least",
  "Module",
];
const widths = header.map((title, column) =>
  Math.max(title.length, ...rows.map((row) => row[column].length)),
);
const line = (cells) =>
  `| ${cells.map((cell, column) => cell.padEnd(widths[column])).join(" | ")} |`;
console.log(`${cpus()[0].model}, Node ${process.versions.node}`);
console.log(`(V8 ${process.versions.v8}), best of ${options.runs} runs`);
console.log();
console.log(line(header));
console.log(line(widths.map((width) => "-".repeat(width))));
for (const row of rows) {
  console.log(line(row));
}
for (const reason of reasons) {
  console.log();
  console.log(reason);
}
if (slower > 0) {
  console.log();
  console.log(`${slower} of ${rows.length} programs are slower when compiled.`);
  process.exitCode = 1;
}
