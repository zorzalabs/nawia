# Changes

The versions of the language and its tools. The extension for VS Code has [its own list](editors/vscode/CHANGELOG.md).

## 1.0.0

The first release.

**The language**

- Static types that the compiler works out inside of functions. `Int`, `Float`, `Bool`, `String`, arrays, maps, structs, enums and functions as values.
- No null and no exceptions: `Option`, `Result`, `?`, and a `match` that has to cover every case.
- Values act like copies, but nothing is copied until one side changes.
- `Int` maths that never wraps around silently. A program that has to stop shows the exact expression.
- A library of about 90 functions and methods, the same in every way of running a program.

**Error messages**

- 87 codes, each with an exact place, plain words and an example in the [docs](https://github.com/zorzalabs/nawia/blob/main/docs/ERRORS.md). Nearly all end with a `help:` line that names a fix.
- Guesses for misspelled names and keywords, and answers for habits from other languages.

**The tools**

- `nawia run`, and `nawia run --wasm`, which compiles the program first.
- `nawia build` makes a WebAssembly module for any engine with garbage collection.
- `nawia check`, `nawia fmt`, `nawia repl`, and `nawia lsp` for editors.
- The [playground](https://zorzalabs.github.io/nawia/), with a [tour](https://zorzalabs.github.io/nawia/#tour) of 13 lessons.
- An extension for VS Code, in the file `nawia-1.0.0.vsix`.

**Install it**

On macOS and Linux:

```sh
curl -fsSL https://zorzalabs.github.io/nawia/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://zorzalabs.github.io/nawia/install.ps1 | iex
```

The programs on the release page are for macOS (Apple Silicon and Intel), Linux with glibc 2.35 or newer (x86-64 and ARM), and Windows (x86-64). They are not signed. If you download one with a browser on a Mac, macOS asks about it. The install script has no such step.
