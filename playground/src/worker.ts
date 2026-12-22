// Runs one program, away from the page. A program can loop for ever, and the
// page stops it by ending this worker. Each run gets a new worker.
//
// A compiled module needs two functions from outside, as with WASI: one that
// writes bytes to the output or to the errors, and one that ends the program
// with an exit code. Browsers without WebAssembly GC can't run what the
// compiler makes, and use the interpreter instead.

import type { Job, Report } from "./protocol";

// Chrome keeps 10 calls of a stack by default. The innermost function of the
// program can be further out, behind functions that the compiler added.
(Error as unknown as { stackTraceLimit: number }).stackTraceLimit = 50;

/// More output than this is not shown, and the program is stopped. The page
/// would get slow, and nobody reads a million lines.
const MAX_OUTPUT = 1_000_000;

/// Output is sent to the page in pieces, not line by line.
const FLUSH_SIZE = 16_384;
const FLUSH_TIME = 40;

function report(message: Report) {
  postMessage(message);
}

/// Collects output and sends it in pieces. Counts characters, and stops the
/// program when there are too many.
class Stream {
  private decoder = new TextDecoder();
  private waiting = "";
  private last = performance.now();
  private total = 0;

  constructor(private readonly kind: "out" | "err") {}

  bytes(bytes: Uint8Array) {
    this.text(this.decoder.decode(bytes, { stream: true }));
  }

  text(text: string) {
    this.total += text.length;
    if (this.total > MAX_OUTPUT) {
      this.waiting += text.slice(0, Math.max(0, text.length - (this.total - MAX_OUTPUT)));
      this.flush();
      throw new TooLong();
    }
    this.waiting += text;
    const now = performance.now();
    if (this.waiting.length >= FLUSH_SIZE || now - this.last >= FLUSH_TIME) {
      this.flush();
      this.last = now;
    }
  }

  flush() {
    this.waiting += this.decoder.decode();
    if (this.waiting !== "") {
      report({ type: this.kind, text: this.waiting });
      this.waiting = "";
    }
  }
}

/// Thrown to leave the program when it calls `proc_exit`.
class Exit {
  constructor(readonly code: number) {}
}

/// Thrown when the program wrote too much.
class TooLong {}

/// Whether the browser stopped the program because its stack was full.
/// Chrome and Safari throw a `RangeError`, Firefox an `InternalError`.
function isStackOverflow(error: unknown): boolean {
  if (!(error instanceof Error)) return false;
  return (
    (error instanceof RangeError && /call stack/i.test(error.message)) ||
    (error.name === "InternalError" && /too much recursion/i.test(error.message))
  );
}

/// What to say about calls that are nested too deeply: the message for the
/// innermost function of the program on the stack. The browsers write their
/// stacks differently, but all of them name a function as `wasm-function[N]`,
/// innermost first. Functions that the compiler added are not in `functions`,
/// so they are skipped. If the stack says nothing useful, the message points
/// at `main`.
function tooDeepMessage(stack: string, table: TooDeep): string {
  for (const match of stack.matchAll(/wasm-function\[(\d+)\]/g)) {
    const message = table.functions?.[match[1]];
    if (message !== undefined) return message;
  }
  return table.main ?? "panic: calls are nested too deeply\n";
}

interface TooDeep {
  main?: string;
  functions?: Record<string, string>;
}

function runCompiled(module: Uint8Array, table: TooDeep): number {
  const out = new Stream("out");
  const err = new Stream("err");
  let memory: WebAssembly.Memory | undefined;
  const wasi = {
    fd_write(file: number, pieces: number, count: number, written: number): number {
      const buffer = memory!.buffer;
      const view = new DataView(buffer);
      let total = 0;
      for (let piece = 0; piece < count; piece++) {
        const start = view.getUint32(pieces + piece * 8, true);
        const length = view.getUint32(pieces + piece * 8 + 4, true);
        const bytes = new Uint8Array(buffer, start, length);
        if (file === 1) {
          out.bytes(bytes);
        } else {
          // What the program printed so far comes before a message.
          out.flush();
          err.bytes(bytes);
        }
        total += length;
      }
      view.setUint32(written, total, true);
      return 0;
    },
    proc_exit(code: number): never {
      throw new Exit(code);
    },
  };
  try {
    const instance = new WebAssembly.Instance(new WebAssembly.Module(module as BufferSource), {
      wasi_snapshot_preview1: wasi,
    });
    memory = instance.exports.memory as WebAssembly.Memory;
    (instance.exports._start as () => void)();
    return finish(out, err, 0);
  } catch (error) {
    if (error instanceof Exit) return finish(out, err, error.code);
    if (error instanceof TooLong) return tooLong(out, err);
    out.flush();
    err.flush();
    if (isStackOverflow(error)) {
      report({ type: "err", text: tooDeepMessage(String((error as Error).stack ?? ""), table) });
      return 101;
    }
    report({ type: "err", text: `error: the WebAssembly engine stopped the program: ${error}\n` });
    return 101;
  }
}

function finish(out: Stream, err: Stream, code: number): number {
  out.flush();
  err.flush();
  return code;
}

function tooLong(out: Stream, err: Stream): number {
  out.flush();
  err.flush();
  report({ type: "tooLong" });
  return 0;
}

async function runInterpreted(source: string, maxDepth: number, table: TooDeep): Promise<number> {
  const out = new Stream("out");
  const { default: init, interpret } = await import("../pkg/nawia_wasm.js");
  await init();
  (globalThis as unknown as { nawiaPrint: (line: string) => void }).nawiaPrint = (line) =>
    out.text(line + "\n");
  try {
    const ending = interpret(source, maxDepth);
    out.flush();
    if (ending === "") return 0;
    report({ type: "err", text: ending });
    return ending.startsWith("error: ") ? 1 : 101;
  } catch (error) {
    if (error instanceof TooLong) return tooLong(out, new Stream("err"));
    out.flush();
    // The interpreter counts its calls, but the browser's stack can be full
    // first.
    if (isStackOverflow(error)) {
      report({ type: "err", text: table.main ?? "panic: calls are nested too deeply\n" });
      return 101;
    }
    report({ type: "err", text: `error: the interpreter stopped: ${error}\n` });
    return 101;
  }
}

onmessage = async (event: MessageEvent<Job>) => {
  const job = event.data;
  const table: TooDeep = JSON.parse(job.tooDeep);
  const code =
    job.engine === "compiled"
      ? runCompiled(job.module, table)
      : await runInterpreted(job.source, job.maxDepth, table);
  report({ type: "end", code });
};
