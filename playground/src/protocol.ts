// What the page and the worker that runs a program say to each other.

/// A program to run. `tooDeep` is the table from `Build.tooDeep`.
export type Job =
  | { engine: "compiled"; module: Uint8Array; tooDeep: string }
  | { engine: "interpreter"; source: string; maxDepth: number; tooDeep: string };

/// What the worker tells the page: a piece of output, a piece of the errors,
/// that the output got too long, or that the program ended with this code.
export type Report =
  | { type: "out"; text: string }
  | { type: "err"; text: string }
  | { type: "tooLong" }
  | { type: "end"; code: number };
