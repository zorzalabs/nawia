# How to help

Thank you for looking here. The most useful thing you can send is **an error message that didn't help you**: the code, what Nawia said, and what you had expected to read. [Open an issue](https://github.com/zorzalabs/nawia/issues/new/choose) for it. Bugs and questions are welcome too.

For a new feature of the language, please open an issue before you write code. Nawia is small on purpose, and it is sad to turn down finished work.

## Building

You need [Rust](https://rustup.rs).

```sh
cargo test --workspace
cargo run --release -p nawia -- run examples/life.nwa
cargo run --release -p nawia -- run --wasm examples/life.nwa
cargo run --release -p nawia -- repl
```

`nawia build` makes a module for any engine with WasmGC, such as [wasmtime](https://wasmtime.dev) (52 or newer: older ones get slow when a program keeps a lot of text in memory):

```sh
cargo run --release -p nawia -- build examples/life.nwa -o life.wasm
wasmtime life.wasm
```

For the VS Code extension, you also need [Node](https://nodejs.org). Its tests download a VS Code of their own, so they don't touch yours:

```sh
cargo build -p nawia         # the extension talks to this one
cd editors/vscode
npm ci
npm test                     # the colours, then the extension in VS Code
npm run package              # makes the .vsix file
```

For the playground, you need Node and [wasm-pack](https://github.com/drager/wasm-pack):

```sh
cd playground
npm ci
npm run wasm                 # the compiler, built for the browser
npm run dev                  # the page, at http://localhost:5173
npx playwright install       # once: the browsers for the tests
npm run build && npm test    # the tests, in Chromium, Firefox and WebKit
```

## Finding your way

[The design](docs/DESIGN.md) explains every part, and why it is the way it is. In short: `crates/syntax` reads the code, `crates/types` checks it, `crates/interp` runs it, `crates/codegen` compiles it, and `crates/diagnostics` draws the messages.

A few rules that hold everywhere:

- **Messages come first.** A new error needs an exact place, plain words, a fix if one can be known, an entry in [ERRORS.md](docs/ERRORS.md) and a snapshot test.
- **No input crashes the compiler**, however broken it is. One mistake gives one message.
- **The interpreter says what is right.** Compiled programs have to do the same, and the tests compare the two.
- If the language changes, [SPEC.md](docs/SPEC.md) changes in the same commit.
- The libraries have to build for the browser: no files, threads or clocks outside of `crates/cli`.

Before you send a pull request:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Some tests compare with files. If a change is meant, let them write the new ones, and read the difference: `INSTA_UPDATE=always` for snapshots, `UPDATE_EXAMPLES=1`, `UPDATE_PLAYGROUND=1`, `UPDATE_DOCS=1` and `NAWIA_UPDATE_DOCS=1` for the others.

`node docs/images/record.mjs` makes the pictures of the README again.

## Making a release

1. Raise the version in `Cargo.toml` (and in the `Cargo.toml` of each crate that names another one), and in `editors/vscode/package.json`. Write down what changed in `CHANGELOG.md`.
2. Once CI is green: `gh workflow run release.yml -f draft=true`. It builds the program for each system, tests the install scripts with it, and makes a draft of the release.
3. Look at the draft, and publish it. That makes the tag, and the install scripts are tested once more with what is public then.

The install scripts take the newest release. So if only the extension gets a release of its own, don't mark that one as the latest.
