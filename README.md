<h1 align="center">Nawia</h1>

<p align="center"><b>Where your bugs go to die.</b></p>

<p align="center">
A small, statically typed programming language with error messages that teach.<br>
The whole compiler runs in your browser, so you can try it right now.
</p>

<p align="center">
<a href="https://zorzalabs.github.io/nawia/"><b>Open the playground</b></a> ·
<a href="https://zorzalabs.github.io/nawia/#tour">Take the tour</a> ·
<a href="#install">Install</a> ·
<a href="docs/SPEC.md">The language</a> ·
<a href="editors/vscode">VS Code</a>
</p>

<p align="center">
<img src="docs/images/fix.gif" width="832" alt="In the playground, someone types scores.lenght(). A message marks the word and asks: did you mean length? One click on the button Apply the fix changes it, and the program runs.">
</p>

## Why Nawia?

- **Its errors explain themselves.** You see your code, a mark under the exact spot, the reason in plain words, and nearly always a `help:` line with the fix. One mistake gives one message, not ten.
- **It knows where you come from.** Write `switch`, `new`, `try` or `x => x + 1`, and it tells you how Nawia says the same thing.
- **No surprises.** No null, no exceptions, no hidden conversions. A `match` has to cover every case, a failure can't be ignored by accident, and changing a value never changes another one behind your back.
- **It runs everywhere.** Programs run in an interpreter or compile to small WebAssembly modules, and both do exactly the same. The playground needs no server, and your code never leaves your browser.

And the name? In Slavic folklore, Nawia (say "NAH-vya") is the land of the dead, at the roots of the world tree. The compiler finds your bugs before your program runs. So this is where they go.

## Install

**macOS and Linux:**

```sh
curl -fsSL https://zorzalabs.github.io/nawia/install.sh | sh
```

**Windows**, in PowerShell:

```powershell
irm https://zorzalabs.github.io/nawia/install.ps1 | iex
```

This downloads one program, `nawia`, and checks that it arrived whole. It needs no administrator. You can read the scripts first ([install.sh](install/install.sh), [install.ps1](install/install.ps1)), or take the program yourself from the [releases](https://github.com/zorzalabs/nawia/releases).

With [Rust](https://rustup.rs), you can build it instead:

```sh
cargo install --git https://github.com/zorzalabs/nawia nawia
```

Then try it:

```sh
nawia repl            # type code and see at once what it does
nawia run hello.nwa   # run a program
nawia --help          # everything else
```

## Nawia in 30 seconds

```nawia
struct Order { item: String, count: Int }

enum Problem {
  Unknown,
  OnlyLeft(Int),
}

/// How many are left after an order.
fn take(stock: Map<String, Int>, order: Order) -> Result<Int, Problem> {
  let left = stock.get(order.item).ok_or(Unknown)?
  if order.count > left { return Err(OnlyLeft(left)) }
  Ok(left - order.count)
}

fn main() {
  let stock = ["apple": 5, "pear": 1]
  let orders = [
    Order { item: "apple", count: 2 },
    Order { item: "pear", count: 3 },
    Order { item: "plum", count: 1 },
  ]
  for order in orders {
    match stock.take(order) {
      Ok(left) => print("{order.item}: fine, {left} left"),
      Err(OnlyLeft(left)) => print("{order.item}: there is only {left}"),
      Err(Unknown) => print("{order.item}: never heard of it"),
    }
  }
}
```

```
apple: fine, 3 left
pear: there is only 1
plum: never heard of it
```

What you see here:

- A map gives an `Option`, because the key may not be there. `ok_or` turns "nothing" into an error, and `?` returns that error at once.
- `stock.take(order)` is another way to write `take(stock, order)`. Every function works like a method.
- `let` is for good, `var` can change. The compiler works out the types inside of functions.
- Leave out one of the three cases, and the compiler names the one that is missing.

The **[tour](https://zorzalabs.github.io/nawia/#tour)** has 13 short lessons that run in your browser. Each one has a mistake to make on purpose.

![In the playground, someone writes a loop over three planets and presses Run. The output shows the planets with their moons.](docs/images/playground.gif)

## Messages, before and after

Good messages take work. This is a typo in `while`, as an early version of this compiler saw it:

```
error[E0201]: there is nothing called `whlie` here

  countdown.nwa:3:3

  3 |   whlie n > 0 {
    |   ^^^^^ not a known name

error[E0102]: two statements on one line

  countdown.nwa:3:9

  3 |   whlie n > 0 {
    |         ^ a second one starts here

  A statement ends where its line ends.

  help: put it on its own line

  3 |   whlie
  4 |   n > 0 {
```

Both are true, and neither helps. This is the same typo today:

```
error[E0128]: this looks like a misspelled `while`

  countdown.nwa:3:3

  3 |   whlie n > 0 {
    |   ^^^^^ `whlie` has no meaning here

  help: did you mean `while`?

  3 |   while n > 0 {
    |   ~~~~~
```

A `switch` out of habit used to give **six** errors, about commas and closures and missing values. Now it gives this one:

```
error[E0111]: Nawia writes `switch` as `match`

  weekend.nwa:2:3

  2 |   switch (day) {
    |   ^^^^^^ `switch` has no meaning here

  help: write `match`

  2 |   match (day) {
    |   ~~~~~
```

A running program that has to stop is just as exact:

```
panic: an Int can't be divided by zero

  average.nwa:2:3

  2 |   numbers.fold(0, fn(sum, n) { sum + n }) / numbers.length()
    |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ 0 / 0

  help: if this number can be zero, check it first
```

The [list of all messages](docs/ERRORS.md) shows each one with an example and its fix.

## In your editor

The [extension for VS Code](editors/vscode) shows these messages while you type, with their fixes one key away. It also has colours, types on hover, completions, and a tidy layout on every save.

![In VS Code, the same typo gets a wavy line. The quick fix menu offers to change it to length, and the line is right.](docs/images/vscode.gif)

It is not in the marketplace yet. Until then, download the `.vsix` file from the [releases](https://github.com/zorzalabs/nawia/releases) and install it: in VS Code, open the Extensions view, then the `...` menu, then "Install from VSIX".

Other editors: `nawia lsp` is a language server on standard input and output. Every editor that speaks the Language Server Protocol can start it.

## Speed

Compiled programs run 1.8 to 18 times as fast as interpreted ones in ten of the eleven benchmarks. These are times of the whole process in seconds, with starting and compiling, on an Apple M1:

| What the program does | `nawia run` | `nawia run --wasm` | In V8, the engine of Chrome |
|---|---|---|---|
| maths with numbers | 1.255 | 0.068 | 0.066 |
| recursion | 1.471 | 0.087 | 0.096 |
| calls of closures | 1.310 | 0.158 | 0.071 |
| counting words with a map | 0.436 | 0.170 | 0.150 |
| keeping a million texts | 0.166 | 0.083 | 0.085 |
| searching in megabytes of text | **0.154** | 0.294 | 0.297 |

Searching in very long texts is the one case where the interpreter wins. The [design](docs/DESIGN.md#speed) says why, and has the whole table. A small program becomes a module of about 14 KB. `node bench/run.mjs` measures it all on your machine.

## Read more

- [The tour](https://zorzalabs.github.io/nawia/#tour): the language in 13 lessons
- [The language](docs/SPEC.md): what every program means
- [The standard library](docs/LIBRARY.md): every function and method
- [All messages](docs/ERRORS.md): each error with an example and its fix
- [How the compiler works](docs/DESIGN.md): the lexer, the types, WebAssembly, and the choices behind them
- [Examples](examples): a JSON parser, the Game of Life, a bank, and more
- [What changed](CHANGELOG.md), and [how to help](CONTRIBUTING.md)

Version 1 is small on purpose. It has no modules, no generics of your own, and no way to read input or files yet. The [end of the spec](docs/SPEC.md#11-not-in-version-1) has the whole list.

Built with the help of Claude AI.

## License

[MIT](LICENSE). A [Zorza Labs](https://github.com/zorzalabs) project.
