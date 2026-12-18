// Runs a module that Nawia made, the way a browser would: with the two
// functions that it needs from outside, and nothing else.
//
//   node host.mjs program.wasm
//
// What the program prints goes to the output, its messages go to the errors,
// and the exit code is the one of the program.

import { readFileSync, writeSync } from "node:fs";

// Thrown to leave the program when it calls `proc_exit`.
class Exit extends Error {
  constructor(code) {
    super(`the program stopped with ${code}`);
    this.code = code;
  }
}

let memory;

const wasi = {
  // Writes pieces of the memory to a file: 1 is the output, 2 the errors.
  // Each piece is two numbers of four bytes, where it starts and how long
  // it is.
  fd_write(file, pieces, count, written) {
    const view = new DataView(memory.buffer);
    let total = 0;
    for (let piece = 0; piece < count; piece++) {
      const start = view.getUint32(pieces + piece * 8, true);
      const length = view.getUint32(pieces + piece * 8 + 4, true);
      writeSync(file, new Uint8Array(memory.buffer, start, length));
      total += length;
    }
    view.setUint32(written, total, true);
    return 0;
  },
  proc_exit(code) {
    throw new Exit(code);
  },
};

const bytes = readFileSync(process.argv[2]);
const { instance } = await WebAssembly.instantiate(bytes, {
  wasi_snapshot_preview1: wasi,
});
memory = instance.exports.memory;
try {
  instance.exports._start();
} catch (error) {
  if (!(error instanceof Exit)) {
    throw error;
  }
  process.exitCode = error.code;
}
