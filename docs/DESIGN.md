# How the Nawia compiler works

[SPEC.md](SPEC.md) says what programs mean. This document says how the compiler gets there, and why it is built this way.

## 1. Overview

```
source ─▶ lexer ─▶ parser ─▶ names and types ─▶ typed tree ─┬─▶ interpreter
            │         │             │                        └─▶ WebAssembly
            └─────────┴──────┬──────┘
                             ▼
                        diagnostics ─▶ terminal, playground, editor
```

Every stage always produces a result, plus a list of diagnostics. A broken file still gives a tree, so later stages can find more mistakes and the editor keeps working while you type. Programs run only when there are no errors.

All stages are plain functions from data to data. Nothing outside the command line tool touches files, clocks, threads or processes, so the same code runs in a browser.

## 2. Crates

| Crate | Job |
|---|---|
| `nawia-diagnostics` | source files, spans, the diagnostic type, the renderer |
| `nawia-syntax` | lexer, AST, parser, formatter |
| `nawia-types` | name resolution, type checker, typed tree |
| `nawia-interp` | tree walking interpreter |
| `nawia-codegen` | WebAssembly backend |
| `nawia-runtime` | the part of compiled programs that is written in Rust (§6). It never becomes part of the compiler |
| `nawia` (in `crates/cli`) | the `nawia` command |
| `nawia-wasm` (in `crates/wasm`) | the compiler for the playground: check, format, build and interpret, with messages as JSON |
| `nawia-lsp` (in `crates/lsp`) | the language server for editors, as a function from messages to messages |

Dependencies point one way, from the bottom of this table to the top. CI builds the library crates for `wasm32-unknown-unknown`, so nothing that can't run in a browser slips in.

## 3. Diagnostics

Good errors are the point of the project, so they are a library of their own and not an afterthought. A diagnostic holds:

- a severity and a stable code, such as `E0301`
- a title: what is wrong, in one line
- labels: a main span, and other spans that explain it ("the function says it returns `Int` here")
- an explanation in plain words, when the title isn't enough
- help, with exact edits when we know the fix

The renderer aims for this:

```
error[E0304]: Array<Int> has no method called `lenght`

  scores.nwa:3:18

  2 |   let scores = [12, 7, 30]
  3 |   let n = scores.lenght()
    |                  ^^^^^^ not a method of Array<Int>

  help: did you mean `length`?

  3 |   let n = scores.length()
    |                  ~~~~~~
```

How the layout works:

- `^` marks the main span, `-` the other spots that explain it, and `~` what a fix changed.
- Only lines with a mark are shown, plus lines the diagnostic asks for as context, such as line 2 above.
- Several labels can share a line. The rightmost text stands next to its mark and the others hang below.
- If many spots are marked, the main one and the first three others are shown. The data always holds all of them. Two spots on one line with the same text show it once.
- A span over several lines is underlined on each of them. Long ones show only the first and the last line.
- A fix shows the lines as they look after it. If it changes many lines, only the first three are shown.
- A line wider than 100 columns is not shown in full, only 72 columns of it around the marks, with `...` where something is left out. A mark on a part that is left out goes below the `...`.
- Explanations and `help:` lines are wrapped at 76 columns. A piece of code in backticks of up to 60 columns stays on one line, because `Point { x: 1 }` is hard to read in two halves.
- Columns count what the reader sees, so wide characters, emoji and tabs line up. Control characters and invisible ones are shown as symbols, so a file can't mess up the terminal or hide what it says.

Rules for the messages:

- **Say what was found, what was expected, and why it was expected.** A type mismatch points at the place that set the expectation.
- **One mistake, one error.** Broken code becomes an error node with an error type. That type fits everywhere, so it causes no follow-up errors.
- **Point at the smallest span that is wrong.**
- **End with a way out.** A `help:` line names a fix wherever one can be known. If the code can be read in two ways, the line names both, each with its fix: for `let x: Int = "hello"`, either the type is wrong or the quotes are. To know this, each expected type carries a note about what decided it: a type that is written down, a parameter, a field, the first item of an array. A message that only says the first line again is worse than none, so a few cases have no `help:`. ERRORS.md lists them.
- **Suggest a name only when fairly sure.** Names are compared by edit distance, and only names that would work in that place are candidates. This goes for variables, functions, types, fields, methods, variants, keywords and the commands of the command line tool.
- **Never blame the reader**, and avoid compiler jargon.

The exact edits also drive quick fixes in editors. The browser and the editor get the same data as JSON. Every message has a snapshot test, so wording changes show up in review, and every code has an entry in [ERRORS.md](ERRORS.md). Each entry shows the real message for its example. A test runs the compiler on the examples and fails if a message on that page is old, has no `help:` line, or comes with a second error.

We write our own renderer, although crates like `ariadne` and `miette` exist. The layout is our main feature, and we want full control over it.

A panic of a running program is a diagnostic too, with the same layout but without a code (SPEC §9).

Codes are grouped: `E00xx` lexer, `E01xx` parser, `E02xx` names, `E03xx` types, `E04xx` patterns, `E05xx` compiling to WebAssembly, `W` for warnings.

Spans are byte offsets into the UTF-8 source. Lines and columns are worked out only for display, because terminals, browsers and editors count columns differently.

## 4. Lexer and parser

**The lexer** is a hand written state machine. Most Nawia tokens form a regular language, so a finite automaton is enough. String interpolation is the exception. In `"a {f("b {x}")} c"` strings and code nest to any depth, and no finite automaton can count nesting. So the lexer keeps a stack of modes, which makes it a small pushdown automaton:

| Mode | On | Does |
|---|---|---|
| code | `"` | push string |
| code | `{` | push code |
| code | `}` | pop, back to the string or the block around it |
| string | `{` | push code |
| string | `"` | pop |
| string, or code inside one | end of the line | report it, and pop everything up to the outermost string |

Each token records whether a newline came before it. The lexer doesn't decide what newlines mean, because that depends on context, which the parser knows. Comments are kept on the side for the formatter and for documentation.

After a mistake the lexer repairs the tokens, so that the parser doesn't complain about the same thing again. Strings end on their line, so a missing quote or brace is noticed at the end of the line. Then the lexer looks for the likely place: in `print("hello)` the quote belongs before the `)`, and in `"hi {name"` the brace belongs before the quote. It goes back there and reads on. A lookalike such as `–` is read as the character that was meant. A semicolon counts as a newline.

A habit from another language, such as semicolons, would give an error on every line. It is reported once, at the first place, with a fix for the whole file. All the other places are attached as labels, so an editor can underline each of them.

**The parser** is recursive descent, with Pratt parsing for expressions. Each operator has a binding power from the table in SPEC §5. Hand written parsers give the best errors, because at every point the code knows what it was trying to read.

**Brackets come first.** Before the parser starts, a small pass matches all brackets. If one is missing, it is added to the tokens at the likely place, and if one is too many, it is left out. So the parser always sees balanced code, and one lost bracket can't confuse the rest of the file. Newlines and the indentation of lines help to find the likely place, but only if the brackets don't match. In correct code, indentation never means anything.

**Recovery.** After an error, the parser puts an error node in the tree and skips to a token where it can safely go on. Inside `( )` and `[ ]` that is the next comma, and in a block it is the next line. It never skips past the end of the brackets that it is in. An error node keeps the parts that could be read, so that later stages know which names were used. No second error is reported at the same token.

Some mistakes show only later in the file. If the program declares a name such as `null`, the word isn't a habit from another language. If a `}` is left over, a `{` is probably missing further up. In these cases the parser starts again with what it has learned, at most eight times.

Every loop must consume a token or stop, so bad input can't hang the parser. Brackets, blocks and the like can be nested 100 deep, and the tree can be 200 deep. This protects the parser and every later stage from a stack overflow, even with the 1 MB that a browser gives them. The tests check both limits.

**Struct literals** need no special case in conditions. `Name { field:` can't start a block, so two tokens of lookahead decide it.

## 5. Types

Checking runs in two steps. First collect all declarations, so order doesn't matter. Then check each function body on its own.

Inside a body, types flow both ways. Where the context expects a type, it is pushed down, which gives closure parameters their types and gives better errors. Otherwise a type is worked out from the parts, with unification variables for the unknown ones, such as the element type of `[]`. Since signatures are always written, inference never leaves the function, and errors stay near their cause.

The generic built-in types are ordinary type constructors inside the checker, so user defined generics can come later without a rewrite.

**Dot calls** are resolved here: field, then built-in method, then function (SPEC §6). When a field wins but the call doesn't fit it, the checker tries the function as well, only to write a better error.

**`?`** is checked against the result type of the nearest function or closure. A mix of `Option` and `Result` is its own error, with the conversion as a suggested edit.

**One mistake, one message.** After a mistake, the type of the code is "error", which fits everywhere, so nothing else complains about it. The same wrong name in many places gives one message with all places attached. Warnings are shown only if there are no errors.

**Constants** are put in order by what they use, checked, and worked out as far as they are `Int`s. So overflow and division by zero in them are found before the program runs.

Exhaustiveness uses Maranget's "usefulness" algorithm. The same algorithm finds missing cases, builds an example of one for the error message, and finds arms that can never run. It can take very long for strange patterns, so it stops after a fixed number of steps and asks for a simpler `match`.

The result is a typed tree: every node has its type, names are resolved, dot calls are turned into plain calls, and captured variables are listed. Both backends start from it, so they can't disagree about what the program says.

## 6. The WebAssembly backend

### WasmGC or our own memory?

**Decision: WasmGC.** Strings, arrays, structs, enums and closures are garbage collected WebAssembly objects. We don't write an allocator or a collector.

| | WasmGC | Linear memory |
|---|---|---|
| Memory management | done by the engine | we write an allocator and reference counts or a collector, and ship them in every program |
| Our types | map almost directly to WasmGC structs and arrays | need hand made layouts |
| Bugs | a bad cast traps, a wrong type fails validation | silent memory corruption |
| Program size | small | larger |
| Where it runs | newer engines only | everywhere |
| Reading strings from outside | must be copied out first | direct |

The risk was support, so we checked it in December 2026.

On by default since:

| Feature | Chrome | Firefox | Safari | wasmtime |
|---|---|---|---|---|
| Garbage collection | 119 | 120 | 18.2 | 47 |
| Typed function references | 119 | 120 | 18 | on in 51, which we tested |

The numbers come from the [WebAssembly feature table](https://webassembly.org/features/). GC has been in every major browser [since December 2024](https://web.dev/blog/wasmgc-wasm-tail-call-optimizations-baseline).

We also tested it, with a module that has the shapes Nawia needs: enum variants as subtypes, closures called through typed references, byte arrays, and two-object cycles that become garbage.

| Engine | Result |
|---|---|
| wasmtime 51.0.1, default settings | correct; 20 GB of cyclic garbage in 1.1 s, using 9 MB of memory |
| wasmtime 51.0.1, `drc` collector | correct until it runs out of memory, because it can't free cycles |
| Node 26 (V8 14.6) | correct; the same 20 GB in 6.9 s, using 76 MB |
| Chrome 159 | correct; 2 GB of the same garbage |

For the browsers, the playground has a page that does the same check with a real Nawia program, `gc-check.html`. It compiles the program with the playground's own compiler and runs it in the browser. The program matches on enum variants, calls closures from an array, builds strings, and makes 100 million cycles: each one a closure that holds the variable that holds it. That is 300 million objects that become garbage. Even at 16 bytes each, they would take 4.8 GB, more than one heap of V8 can hold (Chrome gives a page 3.5 GB). Each cycle lives until the next round, so an engine can't skip making them. The page works out the right answers itself. Results in December 2026, all correct:

| Browser | Time |
|---|---|
| Chromium 161 (Playwright's build) | 3.8 s |
| Firefox 162.0.1 (Playwright's build, on Linux in CI) | 6.4 s |
| WebKit 27.2 (Playwright's build) | 1.4 s |
| Safari 27.3 on macOS 27.3 | 2.2 s |
| wasmtime 52.0.1, the same program with `nawia run --wasm` | 8.4 s, using 16 MB |

The tests of the playground run this check in Chromium, Firefox and WebKit in CI, and `tests/safari.ts` runs it in the real Safari. One thing to watch: the wasmtime 51 API docs still call its copying collector unfinished, yet it is the default and passed this test. It was correct but had a fault that cost a lot of time, which 52 fixed (see "Speed" below). The programs we build don't depend on which collector runs them. Nawia values can form a cycle only through a closure that captures a `var` holding that same closure, so cycles are rare.

We would reconsider if a target without WasmGC became important. Only `nawia-codegen` would change.

**JS string builtins** are not used. They exist only in JavaScript engines, and wasmtime is a main target. Strings are our own UTF-8 byte arrays.

### Types

Each concrete type in the program gets its own WasmGC type, so `Array<Int>` holds raw 64-bit numbers with no boxing.

| Nawia | WebAssembly |
|---|---|
| `Int`, `Float`, `Bool` | `i64`, `f64`, `i32` |
| `Unit` | nothing |
| `String` | immutable use of `(array (mut i8))` |
| `Array<T>` | struct: shared flag, length, backing array |
| `Map<K, V>` | struct: shared flag, entries in insertion order, hash index into them |
| struct | struct: shared flag, fields |
| enum, `Option`, `Result` | base struct with a tag, one subtype for each variant |
| closure | base struct with a typed function reference, one subtype for each set of captures |
| captured `var` | a one-field box |

### Values with copy on write

**Decision:** arrays, maps and structs are values (SPEC §7), implemented with copy on write. Assigning, passing or returning one copies a reference, never the contents. The contents are copied only when one side is changed while the other may still see them.

The interpreter keeps these values behind Rust's `Rc` and changes them through `Rc::make_mut`, which copies only if the count is above one. It must change them in place inside the variable. Taking the value out first would raise the count and cause a needless copy.

WasmGC has no reference counts. So each array, map and struct has a one-bit version of the count, a **shared flag**:

- A new object is not shared.
- When a value is read out of a variable, field or element to be kept somewhere else, it is marked as shared. Reading through it (`a[i]`, `p.x`, `xs.length()`) doesn't count.
- Before a write, each array, map and struct on the path from the variable to the target is checked. If it is shared, it is replaced by a fresh copy that isn't.
- Copying an object marks the arrays, maps and structs directly inside it as shared, because now two parents hold them. Enum values never change in place, but they can hold values that do, so the mark must pass through them too: a value taken out of an enum counts as shared.

The flag never goes back to "not shared". So a value that was shared once may be copied one time too many. That costs time, never correctness.

A `for` loop, and a method that calls a function (`map`, `each` and the like), holds its array while other code runs. The array gets the flag only if that code can change it in place: the body or the arguments change the variable that the array comes from, or closures share that variable and something is called. Otherwise a loop that walks over an array and then pushes to it would copy the whole array in every round.

A call of a function works the same way. Most functions only borrow what they get: they look at it, and it is the caller's again when they end. So an argument that comes out of a variable is passed without the flag, and `total(xs)` followed by `xs.push(1)` in a loop copies nothing. Two things keep this safe:

- A function that keeps its parameter somewhere (in a variable, in another value, in a closure) sets the flag at that spot, as for any value that a second place starts to hold. A function that can give its parameter back as its result (`fn same(xs: Array<Int>) -> Array<Int> { xs }`) is found before any code is written, and its callers set the flag when they pass the value. If that search ever misses a case, the function still sets the flag itself when a borrowed parameter leaves it.
- The caller sets the flag after all if the value can change while the function runs: an argument further to the right changes the variable, or closures share it.

A parameter can't be changed in place (SPEC §4), so the function itself never changes what it borrowed.

**Tests.** Wrong results and needless copies are separate bugs, and the second kind is invisible in a program's output. So both backends count the elements they copy for copy on write. The interpreter always counts. The WebAssembly backend adds a counter only when tests ask for it. The tests check the counts:

| Program | Elements copied |
|---|---|
| assign and pass an array of 100,000 items 1,000 times, only reading it | 0 |
| the same with a big struct, a map, and an array inside a struct | 0 |
| `push` 100,000 times to one array nobody else sees | 0 (growing the backing array is counted apart) |
| share an array of 100,000 items, then change one side 1,000 times | 100,000: one copy, not 1,000 |
| change one row of a shared 1,000 × 1,000 grid | 2,000: the outer array and that row |
| add and remove keys of a map with 100,000 keys that nobody else sees | 0 |
| share a map with 100,000 keys, then change one side 1,000 times | 100,000: one copy |
| change one value of a shared map of 300 maps with 300 keys each | 600: the outer map and that inner map |
| walk a map (`entries`, `values`, `each`), pass it to a function, then add a key, 100 times | 0 |

Because the flag never resets, WebAssembly may copy more than the interpreter in other programs, so only these counts are compared exactly. Random programs that copy and change nested values check that the results are the same.

### Maps

A map keeps its entries in an array, in the order they were added, plus a hash index that points into it. Order is part of the language, so the hash function can't be seen from a program and both backends may use their own. Keys are only `String`, `Int` and `Bool`, so hashing and comparing them needs no user code.

**Removing.** Taking a key out leaves a hole in the rows, so nothing has to move and `remove` takes the same time however big the map is. Walks over the map skip the holes. Both backends clean them up when a `remove` leaves more holes than keys (in rows longer than 16), and give the room back. WebAssembly also drops them when the rows are full and get rebuilt anyway. So a map where keys come and go all the time stays the size of the keys it has, and a cleanup costs at most one step for each key that was added.

**In WebAssembly** a map is a struct: the shared flag and the length, like an array, so `length` and `is_empty` are the ones of arrays. Then a row of keys and a row of values, a table of slots, a row of bytes that marks the holes, and the end of the rows. A slot holds the position of a key plus one, 0 when it is empty, or -1 when its key is gone. A search starts at the slot that the hash points to and goes on to the next slot until it finds the key or an empty slot (linear probing). There are always more than twice as many slots as positions up to the end, so a search soon ends. The hashes: an `Int` times a large odd number, the high 32 bits of that; a `Bool` as it is; a `String` with FNV-1a over its bytes.

`MapEntry` is a struct with `key` and `value` and no flag, because its parts can't change. A value that goes into an entry, into `values()` or into the function of `each` gets the flag, because the map still holds it. So does a value that `get` puts into an `Option`, as for `get`, `first` and `last` on arrays.

### Printing floats, and the runtime

Both backends must print `0.1 + 0.2` as `0.30000000000000004`. Shortest float printing is hard to write by hand in WebAssembly, so a small Rust runtime does it, with the same code the interpreter uses.

The runtime is compiled to WebAssembly once and stored in the repository, so building Nawia needs no extra tools. CI rebuilds it and checks that it matches. The compiler uses it as the base of each program and adds the program's types, functions and exports after the existing ones. The runtime's own indexes stay valid, so no linker is needed. Sections of a module are lists, so adding to one means a new length and more bytes at the end.

The runtime has the printing of numbers, the reading of `Int`s, the checks for `Int` multiplication, division and powers, `%` on `Float`s, `trim`, panics, and the calls to WASI. `crates/runtime/build.sh` builds it with a fixed version of Rust, and Linux and macOS give the same bytes. It has no heap. The memory behind its own belongs to the program.

Every program carries its runtime, so it gets the smallest one that can do the job. There are three builds:

| Build | Size | For |
|---|---|---|
| small | 14 KB | programs that never write a `Float` as text |
| usual | 32 KB | everything but the big things below |
| full | 69 KB | reading a `Float` from text, the maths of `libm`, `to_fixed`, upper and lower case for all of Unicode |

More than half of the usual build is the code that finds the shortest digits of a `Float`, which is why the small one exists. A program needs the full build if it calls one of a few methods, and those can be found before any code is written. Whether a program writes a `Float` as text is harder to see: the `Float` can be deep inside a value that is printed, or in the message of a panic. So the compiler writes the code on top of the small build first. If that code asks for one of the three functions that the small build lacks, the compiler writes it again on top of the usual one. A test holds programs of both kinds to their sizes.

We also looked at leaving out single functions of the runtime that a program never calls. That is not safe: the text formatting of Rust calls functions through a table, so from the bytes alone nobody can say which ones are still needed.

A method that works on text gets it through the memory: the program copies the bytes of its String there, the runtime reads them and writes its answer behind them, and the program makes a new String out of that.

`Int` addition and subtraction are checked right in the code of the program, because they are in every loop. The check looks only at the signs of the numbers and of the result.

`sin`, `exp` and friends come from the `libm` crate in both the interpreter and the runtime. The versions built into operating systems differ in the last digit. `build.sh` compiles the crate from the source that cargo downloaded, in the version of `Cargo.lock`, so both sides use the same code. `floor`, `ceil`, `trunc`, `abs` and `sqrt` are single instructions with one right answer. `round` is written out in both, because the instruction of WebAssembly sends a half to the even neighbour.

`sorted` and `sorted_by` are the same merge sort in both backends, step for step. A function of the program may print or give answers that make no sense, so the questions and their order are part of what a program does.

### The output

`nawia build` writes a `.wasm` file that uses WASI preview 1 for output and exit codes, so `wasmtime program.wasm` runs it. The playground supplies the same few functions in JavaScript. To print, the program copies a string from the GC heap to a buffer in linear memory and passes that on. That is linear memory's only use.

### Panics

A panic message underlines the exact expression that failed, in the same layout as compile errors (SPEC §9). Compiled programs don't have their source file at hand, so the compiler prepares this while building:

- Every operation that can panic has a site: `Int` maths, indexing, `panic`, `expect`. The typed tree keeps the span of the whole expression, so `a + b` is underlined and not just the `+`.
- For each site, the compiler renders the position, source line and underline with the normal renderer, without colour, and stores the text in the program. Sites on the same line share the source line.
- At run time the program passes the site's number and the values involved, such as the index and the length. The runtime fills them in, writes the message to standard error and exits with code 101.

The interpreter builds the same message from the same parts: the compiler calls its functions, with a placeholder for each number. Differential tests compare the full text, so a wrong span in either backend fails a test.

Whether a number is too big or too small is known only at run time, so such a site has both messages. Each line of text is stored once, and messages refer to it, so this costs little.

Running out of stack has no single site, and the module doesn't count its calls: a counter would cost time in every call, and the engine has to watch its stack anyway. The engine stops the program, and the host turns that into the panic of Nawia. `nawia run --wasm` has wasmtime built in. It catches the trap, takes the innermost function of the program from the list of calls that wasmtime gives, and prints "calls are nested too deeply" at the name of that function, with exit code 101. For this, the compiler says where each function of a module is declared. The playground does the same with the error that a browser throws. Only a module that runs in a foreign engine ends with that engine's words: the `wasmtime` command says "call stack exhausted" and exits with 134.

### Functions as values

A function value is an object whose first field is a reference to code. That code takes the object itself as its first parameter. A closure is the same object with more fields, one for each variable that it took along, so a caller never has to know which kind it has.

- A captured `let` is copied into the object. It can't change, so a copy is as good as the variable.
- A captured `var` moves into a box, an object with one field. The closure and the code around it hold the same box, which is how they see each other's changes. A variable gets a new box each time its `let` runs, so closures from different rounds of a loop don't share one.
- A function with a name, a variant such as `Some`, and `print`, `min` and `max` have no object. When one is used as a value, the compiler writes a small function in between, which takes the object and passes the rest on.

`panic` as a value is special, because its message shows the call, and one function value can be called from many places. So a call of a function value that could be `panic` (it takes one `String`) first writes its place to a global. Only the function in between for `panic` reads it.

### Values with parts

`==`, printing and copying for copy on write need code for each type. The compiler writes these functions on demand, one for each type that a program really compares, prints or changes. A function for a type calls those of its parts, and itself if the type contains itself.

So unlike the interpreter (§7), a compiled program uses the call stack to compare or print a value that is nested very deeply, such as a list of a million `Node(1, Node(2, ...))`. If the stack runs out, the program stops with "calls are nested too deeply". Building, passing around and freeing such a value is fine.

### Building text

Interpolation, `join` and the text of a value (`print`, `to_string`) write into a text: an object with a byte array that doubles when it is full, and a count of the bytes in use. At the end the bytes are copied into a String of the exact length.

A program that makes a million short Strings would make a million of these objects and arrays too, twice the garbage of the Strings themselves. So a text that is done goes on a list of spare ones, and the next one that is needed comes from there. A text inside a text (the `"{b}"` in `"a {f("{b}")}"`) takes a second one. The list holds at most 8 texts, and none with room for more than 4,096 bytes, so that one long text doesn't stay in memory for the rest of the run. A long text that is exactly full becomes the String as it is, without a copy.

The digits of an `Int` are written into the text right by the program: it counts them, then fills them in from the back. Only `Float`s go through the runtime and the memory. Tests count the texts that a program makes, in the same way as the copies for copy on write.

### Searching text

`contains`, `index_of`, `split` and `replace` share one search. It looks first at the byte under the end of the text it looks for. If that byte is wrong, and the byte behind it is nowhere in that text at all, nothing can start before it, and the search jumps over the whole stretch. Which bytes are in the text is kept as 64 bits, one for each value of the lowest six bits of a byte. Two bytes can share a bit, which makes a jump shorter but never wrong. A test searches every short text in every text that is a bit longer, over letters of one, two and four bytes, and compares all results with the interpreter.

### Speed

**The rule:** a compiled program is never slower than the interpreter, and a typical one is clearly faster. `node bench/run.mjs` checks it. It runs every program in `bench/programs` and every example three ways: in the interpreter, as WebAssembly in wasmtime (`nawia run --wasm`), and as WebAssembly in V8, the engine of Chrome, through Node. A time is that of the whole process, with starting up and compiling, and the best of several runs. The output must be the same all three ways. If a program is slower when compiled, the command says so and ends with exit code 1. Programs that end in under 0.05 s are left out of the rule: there the time is that of starting up. It is a command and not a test, because times on a shared CI machine say little.

Before and after the work on speed, on an Apple M1 in December 2026, in seconds:

| Program | Interpreter | wasmtime before | wasmtime after | V8 before | V8 after | Module before | Module after |
|---|---|---|---|---|---|---|---|
| `arrays_kept` | 0.128 | 0.134 | 0.052 | 0.091 | 0.093 | 33.4 KB | 15.7 KB |
| `closures` | 1.310 | 0.179 | 0.158 | 0.070 | 0.071 | 35.0 KB | 17.1 KB |
| `copy_on_write` | 0.523 | 0.182 | 0.087 | 0.072 | 0.075 | 39.3 KB | 21.4 KB |
| `maps` | 0.371 | 0.124 | 0.081 | 0.095 | 0.081 | 37.3 KB | 19.6 KB |
| `numbers` | 1.255 | 0.085 | 0.068 | 0.065 | 0.066 | 34.9 KB | 34.8 KB |
| `recursion` | 1.471 | 0.502 | 0.087 | 0.095 | 0.096 | 35.1 KB | 17.2 KB |
| `strings_dropped` | 0.156 | 0.105 | 0.052 | 0.104 | 0.059 | 32.5 KB | 14.8 KB |
| `strings_kept` | 0.166 | **0.855** | 0.083 | 0.150 | 0.085 | 33.2 KB | 15.5 KB |
| `text` | 0.333 | 0.298 | 0.186 | 0.230 | 0.199 | 74.4 KB | 74.9 KB |
| `text_search` | 0.154 | **0.892** | **0.294** | **0.564** | **0.297** | 36.1 KB | 18.5 KB |
| `word_count` | 0.436 | **0.962** | 0.170 | 0.200 | 0.150 | 35.3 KB | 17.6 KB |
| `examples/bank` | 0.003 | 0.034 | 0.010 | 0.030 | 0.031 | 38.6 KB | 20.9 KB |
| `examples/fizzbuzz` | 0.002 | 0.026 | 0.007 | 0.032 | 0.030 | 31.8 KB | 14.0 KB |
| `examples/json` | 0.004 | 0.060 | 0.019 | 0.032 | 0.032 | 85.0 KB | 85.2 KB |
| `examples/life` | 0.006 | 0.033 | 0.010 | 0.031 | 0.031 | 39.8 KB | 22.1 KB |
| `examples/primes` | 0.019 | 0.028 | 0.012 | 0.032 | 0.032 | 33.7 KB | 33.6 KB |
| `examples/shapes` | 0.003 | 0.032 | 0.013 | 0.031 | 0.031 | 34.7 KB | 34.7 KB |

Bold means slower than the interpreter. The examples end too soon to count: what they show is the start of the engine. Node takes 0.03 s for each of them, and nearly all of that is its own start.

**The slow case** was a program that keeps many Strings alive, such as `xs.push("w{i}")` a million times. In wasmtime 51 it took 0.86 s, in the interpreter 0.17 s, and in V8 0.15 s. So it was not the code of the program. With wasmtime's collector turned off, the same module ran in 0.11 s. The cause was how the collector of wasmtime 51 chose between collecting and growing: it made its heap bigger only when a collection left it almost full. Each String that the program kept came with about twice its size in garbage, so every collection freed two thirds of the heap, which looked like enough. The heap stayed small, and the collector ran about 30 times before each doubling, each time copying everything that was alive. A million Strings took 320 collections, where a million arrays, which leave less garbage, took 24. V8 never had this fault. wasmtime 52 fixed it, so the fix here was to use 52, and the versions before it are ruled out in `Cargo.toml`. The same change made the `recursion` row more than four times as fast.

What else changed, each with the row that shows it:

- **Text is built in an object that is used again**, and the digits of an `Int` are written in place (see "Building text"). `strings_dropped` went from 0.104 s to 0.059 s in V8.
- **The search jumps** (see "Searching text"). `text_search` went from 0.89 s to 0.29 s in wasmtime.
- **wasmtime compiles on all cores.** That is its `parallel-compilation` feature. `nawia run --wasm` of `fizzbuzz` went from 27 ms to 11 ms, of `json` from 59 ms to 20 ms. It is in the command line tool only, where threads are allowed.
- **A runtime without the printing of Floats** for programs that don't need it (see "Printing floats, and the runtime"). Most modules lost 18 KB, which is more than half.

Looked at and left alone:

- **The optimization level of wasmtime.** The default, for speed, is the best of the three. Without optimization almost every program runs a bit slower, and none starts faster by an amount that counts. Inlining between functions made every program slower, and it can take frames out of the stack that the message for nested calls counts.
- **A cache for `nawia run --wasm`.** After the change above, a whole run of an example takes 7 to 19 ms, with starting the engine and compiling. A cache would need files, a rule for when they are stale, and either more dependencies or `unsafe` code to load compiled code. It is not worth that.
- **The interpreter.** Variables are already slots with a number, not names. In a program that does little but call functions, about a fifth of the time goes into the list of arguments that each call makes. Passing them without a list would make the code that the spec is checked against harder to read, for a backend that is the slow one by design.
- **Closures in wasmtime** take twice as long as in V8 (`closures`). The time is in the call through a reference, which is slower in wasmtime. The program has no cheaper way to call a function that it only knows as a value.

**The one exception** is searching in a long text, the `text_search` row. A compiled program reads a String one byte at a time, and the engine checks every read against the length. The interpreter searches with the code of Rust's library, which looks at 16 bytes at once. WebAssembly has such instructions too, but only for linear memory, not for the arrays of the collector, and there is no fast way to move bytes from one to the other. The parts of that row, without building the page of 3.5 MB: 40 searches for a text that almost fits in many places take 0.02 s in the interpreter and 0.14 s in wasmtime; cutting the page up five times takes 0.04 to 0.08 s in the interpreter and 0.05 to 0.09 s compiled. Nawia programs can't read input, so a text of that size comes only from the program itself, and for texts of a few hundred bytes the difference is too small to measure. The program says in a comment that it is known to be slower and why, and the command prints that below the table and doesn't count it.

## 7. Interpreter and differential testing

The interpreter is the reference: simple code that follows the spec line by line, slow but easy to trust.

**The host** is a trait with two jobs: it takes the output, and it says how deep the interpreter may nest its own calls. So tests and the browser can capture the output, and endless recursion gives a Nawia panic and not a crash. Every nested expression, block and call is one level. A test measures how much of the call stack a level needs, for many kinds of nesting. The command line tool runs everything on a thread with a 256 MB stack, which is enough for tens of thousands of nested calls.

**Deep values** are a danger of their own. A list of a million `Node(1, Node(2, ...))` is fine to build in a loop, but freeing, comparing or printing it with recursion would use up the stack. These three use a list of things to do instead.

**Captured variables** move to a shared place the first time that a closure uses them. All others stay in the frame of their function.

**Known limit:** a closure that captures the `var` that holds it is never freed, because values are counted references. WebAssembly has a real garbage collector.

Every example and many generated programs run in both the interpreter and compiled WebAssembly under wasmtime. Standard output, exit code and panic message must be the same. If they differ, the spec decides who is right. The tests also check that each module is valid, and try every operator with every pair of numbers from a list of edge cases.

A test with random input must be able to show its failure again. proptest prints the seed of a failing case and adds it to a file in a `proptest-regressions` folder next to the test, and later runs try the cases of that file first. These files are committed, so a case that failed once stays a test. In CI the file is lost, but the seed is in the log as a line `cc ...` that can be added to the file by hand. A run with many cases, for a search: `PROPTEST_CASES=10000 cargo test --release -p nawia-codegen aliasing`.

## 8. Tools on top

- **REPL:** each input is checked on its own, against everything declared before. Messages can point at earlier inputs, because all of them together are one source text. A `let` outside of functions is a constant, so functions can use it, as in a file. Any name can be declared again. Old code was checked with the old types, so it keeps the old declaration, except if a new function has the same types: then old code calls the new one. If an input panics, its declarations don't exist.
- **Formatter:** one style, no options, see below.
- **Playground:** the compiler runs in the page, and programs run as compiled WebAssembly in a Web Worker, so an endless loop can be stopped. Browsers without WasmGC use the interpreter. See below.
- **Language server:** `nawia lsp` shows the messages in an editor while you type, with types on hover, the way to a declaration, completions and fixes. See below.

### The formatter

`nawia fmt` gives all Nawia code one style. There is nothing to set, so there is nothing to argue about. A file with a syntax mistake is not touched, because a formatter that guesses could lose code.

**The style.** Two spaces for each level, and lines of at most 80 columns. What stands between brackets is on one line if it fits. If not, each item gets its own line, with a comma after the last one too. A long line of operators breaks after each operator, because a line that starts with `-` would be a new statement. A chain of three or more calls that doesn't fit gets one call per line. A closure or a block as the last value of a call opens on the first line and closes on the last, as in `names.each(fn(name) {`. Comments at the ends of lines that follow each other are lined up, with two spaces before the `//`.

**What the writer decides.** Three things about line ends are kept, since they say something about the code. A list whose first item starts on a new line stays one item per line. A block that is written on one line stays on one line, if all of it fits. If not, the block opens before anything inside of it breaks, so a `{` never stays on a line where its block doesn't end. A chain with a line break before a `.` keeps one call per line. Empty lines are kept too, but several become one. Declarations that need more than one line get an empty line around them.

**How it works.** The formatter walks the tree and builds a description of the code that leaves open where lines end: text, places where a line may end, and groups. A group is on one line if it fits. If not, every place for a line end directly inside becomes one. This is the idea of Wadler's "A prettier printer", which most formatters of today use. Because it prints from the tree, the formatter can't change what a program means by accident.

Comments, empty lines and the three choices above are not in the tree. They come from the source, by position: each list of things (statements, items of a list, fields) takes the comments that stand before, behind and between its members. A comment in a place with no list of its own, as in the middle of `a + b`, moves to the line above the statement.

**Tests.** For every example, every code block of the documents and thousands of random programs with random line ends and comments: the tree is the same as before, no comment is lost, and formatting the result again changes nothing. The examples and the code in the specification are kept in this style, and a test fails if they are not.

### The playground

The playground is a static page on GitHub Pages, in `playground/`. Nothing goes to a server: the compiler runs in the page, and programs run in the browser.

**The compiler in the page.** `nawia-wasm` is the compiler for the browser, built with `wasm-pack`. It has four calls: `check`, `format`, `build` and `interpret`. A message comes out as JSON: its places for the editor, its help with the exact edits, and its text as `nawia` prints it, with colour codes. The page shows that text in full, so the marks below the code, the explanation and every `help:` line look the same as in a terminal. Places are counted in UTF-16 units, as JavaScript counts them. There is also a version of the text wrapped at 40 columns, for phones: a phone shows about 40 columns of code, and a line of a message that is wrapped again by the browser is hard to read. Only the words wrap. Lines of code stay as they are, so that the marks below them still fit.

The editor is CodeMirror. After each change, the page checks the code, and every message gets a squiggle at its main place and a dashed line at each other place, with that place's words when the pointer rests on it. A help with exact edits becomes a button that applies them, in the tooltip and below the message in the list.

**Running.** Run builds the program, and a new worker runs the module. Stop ends that worker, which is the only way to stop a loop that never calls out. Output goes to the page in pieces, and after a million characters the program is stopped. The module needs `fd_write` and `proc_exit` from WASI, which the worker writes in a few lines of JavaScript. The text in the output panel is what `nawia run` writes: the warnings, an empty line, the output, and how the program ended.

**A full stack.** A program that calls itself without end fills the stack, and the browser throws an error: a `RangeError` in Chrome and Safari, an `InternalError` with "too much recursion" in Firefox. The worker turns it into the panic that `nawia run --wasm` prints. The stack of the error names functions as `wasm-function[N]` in all three browsers. `build` gives the page a table from the place of each function in the module to its message, made with `Compiled::functions`. The worker takes the innermost function that is in the table. Functions that the compiler added are not, so they are skipped. If nothing fits, the message points at `main`.

A worker has a small stack, about 1 MB, and a page can't make it bigger. Code that was just loaded also uses big frames. So compiled programs nest far less deeply in a browser than in wasmtime. A function like `down(n - 1)` gets this far before the stack is full:

| Browser | Calls |
|---|---|
| Chromium 161 | 5,300 |
| WebKit 27.2 (Playwright) | 1,100 |
| Safari 27.3 | 1,570 |

**Without WasmGC.** If `WebAssembly.validate` turns the module down, the worker runs the program in the interpreter instead, from the same `nawia-wasm`. `?engine=interpreter` in the address asks for it, for tests. The interpreter counts how deeply it nests and stops at 400 levels. That is below what the stack holds in every browser we measured (about 1,400 levels in Chromium, 550 in WebKit), so the interpreter shows its own message with the exact call. The examples need at most about 100 levels. If the stack still runs out first, the worker shows the same panic at `main`. Rust code in WebAssembly also has a second stack, in the memory of the module, and when that one is full the program ends with a bare memory error. So the compiler's module gets 8 MB for it instead of 1 MB, and the browser's stack is always full first.

**The tour.** `#tour` in the address opens a panel above the editor with one lesson at a time, `#tour=maps` a certain one. A lesson is a program and the same program with one mistake, in `playground/src/tour`. A CLI test runs all of them, in the interpreter and as WebAssembly, and checks that each mistake gets exactly one message with a `help:` line. The browser tests compare the playground with the same files. While the tour is open, the page doesn't keep the code as a draft, so a person's own program is still there afterwards.

**Share links.** The code goes into the part of the address after `#`, which browsers never send to a server, compressed with deflate and written in base64 for URLs. A short program makes a link of a few hundred characters. A link longer than 200,000 characters, or one that unpacks to more than a million characters of code, is not read, and a broken link only gets a note. Without a link, the page opens the last code typed in this browser.

**Tests.** Playwright runs the tests in Chromium, Firefox and WebKit, the builds that it brings along, in CI on Linux. Every example and every program in `playground/tests/programs` must show what `nawia run` prints, with both engines. A CLI test runs the same programs through `nawia run` and `nawia run --wasm` and compares them with the same files. Other tests check squiggles, fixes, share links, stopping, and a full stack. Playwright's WebKit is not Safari, so `tests/safari.ts` runs the main checks in the real Safari through `safaridriver`. The Firefox that Playwright brings doesn't start on macOS 27, so Firefox runs only in CI for now.

**Size.** The compiler is 1.31 MB, built with the `web` profile: optimized for size, with link time optimization. GitHub Pages sends it as 500 KB with gzip. The page with CodeMirror adds 140 KB, so a first visit loads about 650 KB.

### The language server

`nawia lsp` speaks the Language Server Protocol, so every editor that knows it can show Nawia's messages while you type.

**A function from messages to messages.** `nawia-lsp` takes one message of the editor as JSON and gives back the messages to send. Like every library crate, it reads no files and starts nothing. So it also builds for the browser, and its tests need no process. Reading the messages from standard input, each with its `Content-Length` header, is a few lines in the command line tool.

This is why it doesn't use the `lsp-server` crate, as first planned. That crate is about the threads and pipes around a server, which is the part we keep out of the libraries. What is left to write by hand is small, because the server answers each message at once. Its only dependency is `serde_json`, for the JSON.

**After each change the whole file is checked again.** Programs are single files, and checking one takes less time than a key press. The editor sends only what changed, as a range and the new text, and the server keeps the text of each open file. Places are counted as the protocol wants them: a line, and the UTF-16 units before the place in that line. A line can end with `\n`, `\r\n` or a lone `\r`.

**Messages.** The editor draws the squiggle itself, so it gets the words of a message without the picture: the title, the label, the explanation and every `help:` line. The other places of a message become links, and each one also gets a hint of its own, so the words about it show up where it is. The code is a link to its entry in ERRORS.md. A `help:` with exact edits becomes a quick fix. Unused variables and code that can never run are marked as not needed, which editors show faded.

**The notes of the checker.** Hover, go to definition and completions have to know what a name stands for, also in a broken program, which a program in an editor mostly is. The typed tree is there only for a correct one. So the checker can take notes while it works (`nawia_types::analyze`): for each name whose meaning it finds, the place and the meaning. A declaration counts as a use of itself. The server only looks up the name under the pointer. Documentation is the `///` lines right above a declaration, and for the library the sentences of the table that also makes LIBRARY.md.

**Completions.** What can be written at a place depends on the variables that can be seen from there, and after a dot on the type of the value before it. The checker knows both, so the server asks it and has no scope rules of its own. It puts a name that no program has, `cursor__nawia__`, where the cursor is, and checks that text. When the checker comes to this name, it writes down the variables around it, or the type before the dot.

After a dot come the fields, then the methods of the library, then every function of the program whose first parameter takes the value: `x.f(y)` is another way to write `f(x, y)`, so this is how people find functions. A function goes in as a dot call, without its first parameter. If a field has the same name, `x.f` means the field (SPEC §6). Then the function is offered as `f(x, ...)`, and choosing it also takes away the value and the dot. Nothing is offered inside the text of a string or a comment, and nothing where a new name is being written.

**Formatting** gives the layout of `nawia fmt`. Only the lines that differ are replaced, so that the cursor stays where it is. A file with a syntax mistake is not touched.

**If the compiler has a bug** and panics, that one request fails with a note to report it, and the server goes on. An editor must not lose its server in the middle of a file.

**Tests.** A pretend editor sends the real messages as JSON: opening and changing a file, hover, definition, completions, fixes, the outline. One test types every example one character at a time and asks for everything on the way, another one deletes them from the end, and a third one asks at every place of a file. A test of the command line tool has a whole conversation with the real process.

### The VS Code extension

`editors/vscode` is a thin client. It has no knowledge of the language in code: it finds `nawia`, starts `nawia lsp` and lets VS Code talk to it. So the editor and the command line can never disagree about a program.

**Finding `nawia`.** First the setting `nawia.path`, then the one a terminal finds, then `~/.cargo/bin`, because an editor started from the Dock doesn't always know that folder. If there is none, or one from before `nawia lsp`, a message says so and how to get it. A folder that isn't trusted can't set `nawia.path`, since that names a program to run.

**Colours** come from a TextMate grammar, which VS Code can use before the server has started, and without `nawia` at all. It follows the lexer: the same keywords, numbers and escapes, code inside of strings, and strings that end with their line. It is a second description of the tokens, so tests hold it to the first: every keyword of the lexer must be one in the grammar, every piece of every example must get a colour, and nothing may stay open at the end of a line. The colours of the examples are snapshots.

**Tidy on save** asks the server, which runs the formatter of `nawia fmt`. The extension turns it on for Nawia files, and a setting turns it off.

**Tests** run in a VS Code that they download, with a profile of its own, so they need no editor on the computer and change no settings. CI packages the extension, installs the package as a person does, and runs the tests against that, on Linux, macOS and Windows. There is no test framework: a test is a name and a function. If a run fails, the logs of VS Code are kept, and CI uploads them, because they say what the editor did when the tests can't.

**Dependencies.** `vscode-languageclient` speaks the protocol on the editor's side, and is the only one that ships. `esbuild` puts it and our code into one file. The rest is for tests and packaging: `@vscode/test-electron`, `@vscode/vsce`, `typescript`, and `vscode-textmate` with `vscode-oniguruma`, the engine that VS Code itself colours with.

### Releases

`.github/workflows/release.yml` builds `nawia` on a machine of each system, puts the programs into archives with the licences of everything inside them, and packages the extension. Then it runs the install scripts on clean machines with exactly those files, and a program with what they installed. Only when all of that worked, and only if a person asked for it, it makes a draft of a release. A person publishes it.

The install scripts are in `install/`, and are served next to the playground for a short address. Tools like `dist` write such scripts and the workflow for you. We looked at it: it publishes the release at the end by itself, and its scripts are many times longer than ours. These are short enough to read before you run them, and their errors say what to do, as those of the compiler. They check the download against its checksum, try the new program before it replaces an old one, and touch nothing but the folder of the program (and the PATH on Windows).

The programs for Linux are built on the oldest Ubuntu that GitHub has, because a program needs a glibc at least as new as the one it was built with. The one for Windows has the C library inside, so it starts on a computer without Microsoft's package for it.

## 9. Names

Checked in December 2026. `nawia` was free on crates.io, npm, PyPI and the VS Code marketplace, and we found no programming language with that name. So the packages are `nawia` and `nawia-*`, and the command is `nawia`.

Source files end in `.nwa`. Some old formats use it too (WindowBlinds animations, OpenNWA automata), but no programming language known to GitHub does. `.nw` was not an option, since noweb uses it.

## 10. Dependencies

Few, and each for a reason. In use: `unicode-width`, which knows how many columns a character takes in a terminal. Underlines need that, and the tables behind it are too big to write by hand. `wasm-encoder` writes the instructions and sections of modules. `libm` has the maths that must give the same digits everywhere (see §6). `wasm-bindgen`, in `nawia-wasm` only, makes the calls between JavaScript and the compiler, which would otherwise copy every String in and out of memory by hand. `serde_json`, in `nawia-lsp` only, reads and writes the JSON that editors speak. Reading JSON by hand is easy to get wrong, above all the escapes in strings. `wasmtime`, in the command line tool only, runs compiled programs for `nawia run --wasm`. It is big, but only with the engine inside can the tool turn a full stack into a message of Nawia. Its `parallel-compilation` feature brings `rayon` along, and makes the engine start in less than half the time (see "Speed" in §6). The tests of the backend use the same version with the same features, so cargo builds the engine once. Only for tests: `insta` (snapshots), `proptest` (random input), `wasmparser` (checking modules).

The playground has its own few, from npm. CodeMirror is the editor: a good editor for code, with squiggles, tooltips and keys that also work on phones, is a project of its own. Vite makes the page, the worker and the compiler into static files for GitHub Pages. TypeScript checks the code of the page. Only for tests: Playwright, which drives three browser engines, and the types of Node.
