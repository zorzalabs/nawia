# Nawia

**Where your bugs go to die.**

Nawia is a small, statically typed, general purpose programming language with two goals:

- **Error messages that teach.** The compiler shows your code, underlines the exact spot, explains the problem in plain words and suggests a fix.
- **Everything in the browser.** The compiler itself runs as WebAssembly, so you can try the language without installing anything.

**[Try it in the playground](https://zorzalabs.github.io/nawia/).** It runs in your browser, and your code is never sent to a server.

> **Status: early work.** You can run programs, try things out in a REPL or the playground, and let the compiler explain what is wrong. Every program runs in two ways that do the same: in an interpreter, and compiled to WebAssembly.

```
struct Point { x: Float, y: Float }

enum Shape {
  Circle(Point, Float),
  Rect(Point, Point),
}

fn area(s: Shape) -> Float {
  match s {
    Circle(_, r) => 3.14159 * r * r,
    Rect(a, b) => (b.x - a.x) * (b.y - a.y),
  }
}
```

No null, no exceptions, no semicolons. A `match` must cover every case, and a value never changes behind your back.

This is what its error messages look like:

```
error[E0304]: Array<Int> has no method called `lenght`

  scores.nwa:3:18

  2 |   let scores = [12, 7, 30]
  3 |   let n = scores.lenght()
    |                  ^^^^^^ not a method of Array<Int>

  help: did you mean `length`?
```

A running program that has to stop is just as exact:

```
panic: this addition is too big for an Int

  bank.nwa:12:15

  12 |   let total = balance + deposit
     |               ^^^^^^^^^^^^^^^^^ 9223372036854775807 + 1

  An Int holds whole numbers up to 9223372036854775807.
```

## Why Nawia?

In Slavic folklore, Nawia (say "NAH-vya") is the land of the dead: the underworld at the roots of the world tree, ruled by the god Weles. This compiler catches your bugs and explains them before your program ever runs. So Nawia is where your bugs go to die.

## Read more

- [The language](docs/SPEC.md)
- [The standard library](docs/LIBRARY.md)
- [How the compiler works](docs/DESIGN.md)
- [All error codes](docs/ERRORS.md)

## Building

You need [Rust](https://rustup.rs).

```sh
cargo test --workspace
cargo run --release -p nawia -- run examples/life.nwa
cargo run --release -p nawia -- repl
```

A program can also run as WebAssembly, or become a module for any engine with WasmGC, such as [wasmtime](https://wasmtime.dev):

```sh
cargo run --release -p nawia -- run --wasm examples/life.nwa
cargo run --release -p nawia -- build examples/life.nwa -o life.wasm
wasmtime life.wasm
```

`nawia fmt FILE` tidies up the layout of a program, in the one style that all Nawia code has.

There are more programs in [examples](examples).

To work on the playground, you also need [Node](https://nodejs.org) and [wasm-pack](https://github.com/drager/wasm-pack):

```sh
cd playground
npm ci
npm run wasm                 # the compiler, built for the browser
npm run dev                  # the page, at http://localhost:5173
npx playwright install       # once: the browsers for the tests
npm run build && npm test    # the tests, in Chromium, Firefox and WebKit
```

## License

[MIT](LICENSE). A [Zorza Labs](https://github.com/zorzalabs) project.
