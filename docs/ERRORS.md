# Error codes

Every message of the compiler has a code, such as `E0001`. This page has an entry for each one: what it means, an example, what the compiler says about that example, and the example again without the mistake.

The messages on this page are the real ones. A test runs the compiler on every example and compares, so they can't go out of date. Nearly all of them end with a `help:` line that names a fix. If the compiler can't tell which of two things was meant, the line names both, each with its fix. The [last section](#messages-without-a-help-line) lists the few cases without one.

The codes are grouped: `E00xx` is about single words, numbers and characters, `E01xx` about the structure of the code, `E02xx` about names, `E03xx` about types, and `E04xx` about patterns. Warnings start with `W`. `E05xx` is kept for compiling to WebAssembly and has no codes at the moment: every program that passes the checks compiles.

When the same habit from another language shows up many times in a file, such as semicolons, it is reported once. The message marks the first few places, and the fix covers all of them.

## Words, numbers and characters

### E0001: a string never ends

A string has to end on the line where it starts.

```nawia
fn main() {
  print("hello)
}
```

```text
error[E0001]: this string never ends

  main.nwa:2:9

  2 |   print("hello)
    |         ^ it starts here

  A string has to end on the line where it starts. For a line break in the
  text, write `\n`.

  help: add the missing quote

  2 |   print("hello")
    |               ~
```

Add the missing quote. For a line break in the text, write `\n`.

```nawia
fn main() {
  print("hello")
  print("two\nlines")
}
```

### E0002: wrong quotes

Strings need plain double quotes. Single quotes and curly quotes don't work. Curly ones often come along when code is copied from a web page.

```nawia
let name = 'Ada'
```

```text
error[E0002]: strings need plain double quotes

  main.nwa:1:12

  1 | let name = 'Ada'
    |            ^ this is a single quote

  help: use `"` on both sides

  1 | let name = "Ada"
    |            ~   ~
```

```nawia
let name = "Ada"
```

### E0003: a `{` in a string is never closed

In a string, everything between `{` and `}` is code, and its value becomes part of the text. It has to end on the same line.

```nawia
fn greet(name: String) {
  print("hello {name")
}
```

```text
error[E0003]: this `{` in a string is never closed

  main.nwa:2:16

  2 |   print("hello {name")
    |                ^ code starts here

  In a string, everything between `{` and `}` is code, and its value becomes
  part of the text. It has to end on the same line.

  help: close it after the code

  2 |   print("hello {name}")
    |                     ~
```

Close the brace. For a plain brace in the text, write `\{`.

```nawia
fn greet(name: String) {
  print("hello {name}")
  print("a plain \{")
}
```

### E0004: unknown escape

In a string, a `\` gives the next character a special meaning. Only these exist: `\n` (new line), `\t` (tab), `\r` (carriage return), `\"`, `\\`, `\{`, `\}`, `\0` (the character with number 0) and `\u{...}` (any Unicode character).

```nawia
let path = "C:\docs"
```

```text
error[E0004]: Nawia doesn't know the escape `\d`

  main.nwa:1:15

  1 | let path = "C:\docs"
    |               ^^ a `\` gives the next character a special meaning

  These exist: `\n` `\t` `\r` `\"` `\\` `\{` `\}` `\0` `\u{1F480}`.

  help: for a plain backslash, write two

  1 | let path = "C:\\docs"
    |               ~
```

For a plain backslash, write two.

```nawia
let path = "C:\\docs"
```

### E0005: bad Unicode escape

`\u{...}` is the character with that number in Unicode. The number is written in hex, with one to six digits, and the braces are required.

```nawia
let skull = "\u1F480"
```

```text
error[E0005]: `\u1F480` doesn't stand for a character

  main.nwa:1:14

  1 | let skull = "\u1F480"
    |              ^^^^^^^ the number has to be in braces

  `\u{...}` is the character with that number in Unicode, written in hex. For
  example, `\u{1F480}` is 💀.

  help: put the number in braces, as in `\u{41}`
```

```nawia
let skull = "\u{1F480}"
```

### E0006: bad number

The number isn't written in a way that Nawia understands. A decimal point needs a digit on both sides. An `_` has to stand between two digits. Letters can't follow a number directly, so names can't start with a digit. Hex numbers start with `0x` and binary ones with `0b`. There are no octal numbers.

```nawia
let half = .5
let big = 1_000_
```

```text
error[E0006]: a digit has to come before the decimal point

  main.nwa:1:12

  1 | let half = .5
    |            ^ nothing comes before it

  help: add a zero

  1 | let half = 0.5
    |            ~

error[E0006]: an `_` in a number has to be between two digits

  main.nwa:2:16

  2 | let big = 1_000_
    |                ^ this one isn't

  help: leave it out

  2 | let big = 1_000
```

```nawia
let half = 0.5
let big = 1_000
```

### E0007: number too big

An `Int` holds whole numbers from -9223372036854775808 to 9223372036854775807. The biggest `Float` is about 1.8e308.

```nawia
let stars = 200000000000000000000000
```

```text
error[E0007]: this number is too big for an Int

  main.nwa:1:13

  1 | let stars = 200000000000000000000000
    |             ^^^^^^^^^^^^^^^^^^^^^^^^ it doesn't fit

  An Int holds whole numbers from -9223372036854775808 to 9223372036854775807.

  help: if it doesn't have to be exact, add `.0` to make it a Float
```

If the number doesn't have to be exact, use a `Float`.

```nawia
let stars = 2e23
```

### E0008: unknown character

The character has no meaning outside of strings and comments.

```nawia
let both = true & false
```

```text
error[E0008]: Nawia doesn't use the character `&`

  main.nwa:1:17

  1 | let both = true & false
    |                 ^ this has no meaning outside of strings and comments

  help: for "and", write `&&`

  1 | let both = true && false
    |                 ~~
```

The message suggests a replacement when there is one. For example, "and" is `&&`.

```nawia
let both = true && false
```

### E0009: lookalike character

The character looks like one that Nawia uses, or is another way to write it, but it is a different character. Invisible characters and special spaces belong here too. They often come along when code is copied from a web page or a document.

```nawia
let width = 80 – 2
```

```text
error[E0009]: this looks like `-`, but it's a different character

  main.nwa:1:16

  1 | let width = 80 – 2
    |                ^ this is `–`, U+2013

  Characters like this often come along when code is copied from a web page or
  a document.

  help: use the plain `-`

  1 | let width = 80 - 2
    |                ~
```

Here the dash is longer than a minus sign. Use the plain character.

```nawia
let width = 80 - 2
```

### E0010: a letter that names can't use

Names use the letters a to z and A to Z, digits and `_`. Strings and comments can hold any text.

```nawia
let żółw = "żółw"
```

```text
error[E0010]: names can only use the letters a to z

  main.nwa:1:5

  1 | let żółw = "żółw"
    |     ^^^ `żół` can't be in a name

  Capital letters, digits and `_` are fine too. Strings and comments can hold
  any text.

  help: write it as `zolw`

  1 | let zolw = "żółw"
    |     ~~~~
```

```nawia
let zolw = "żółw"
```

### E0011: semicolon

Nawia doesn't use semicolons. A statement ends where its line ends.

```nawia
let width = 40;
let height = 20;
```

```text
error[E0011]: Nawia doesn't use semicolons

  main.nwa:1:15

  1 | let width = 40;
    |               ^ not needed
  2 | let height = 20;
    |                - not needed

  A statement ends where its line ends.
  There is 1 more like this in the file.

  help: leave it out, and put each statement on its own line

  1 | let width = 40
  2 | let height = 20
```

```nawia
let width = 40
let height = 20
```

### E0012: block comment

Nawia has no `/* */` comments.

```nawia
/* The size
   of the board. */
let size = 8
```

```text
error[E0012]: Nawia has no `/* */` comments

  main.nwa:1:1

  1 | /* The size
    | ^^ this looks like the start of one

  help: start each line of the comment with `//`

  1 | // The size
    | ~~
  2 |    // of the board.
    |    ~~~
```

Start each line of the comment with `//`.

```nawia
// The size
// of the board.
let size = 8
```

### E0013: comment with `#`

Comments start with `//`, not with `#`.

```nawia
# The size of the board.
let size = 8
```

```text
error[E0013]: comments start with `//`

  main.nwa:1:1

  1 | # The size of the board.
    | ^ this doesn't start a comment in Nawia

  help: write `//` instead

  1 | // The size of the board.
    | ~~
```

```nawia
// The size of the board.
let size = 8
```

## Structure

### E0101: something is missing, or can't stand here

The code stops making sense at this place. The message says what could come here instead.

```nawia
fn main() {
  let x = 1 +
}
```

```text
error[E0101]: a value is missing after `+`

  main.nwa:2:14

  2 |   let x = 1 +
    |              ^ it should come here

  help: write the value behind the `+`, or remove the `+`
```

```nawia
fn main() {
  let x = 1 + 2
}
```

### E0102: two statements on one line

A statement ends where its line ends. There is no symbol to put two of them on one line. The same message appears if the parentheses of a call are missing, as in `print "hello"`.

```nawia
fn main() {
  let a = 1 let b = 2
}
```

```text
error[E0102]: two statements on one line

  main.nwa:2:13

  2 |   let a = 1 let b = 2
    |             ^^^ a second one starts here

  A statement ends where its line ends.

  help: put it on its own line

  2 |   let a = 1
  3 |   let b = 2
```

```nawia
fn main() {
  let a = 1
  let b = 2
}
```

### E0103: a bracket is never closed

Each `(`, `[` and `{` needs a partner. The message points at the one without a partner. The fix shows the likely place for the missing one, but only you know where it really belongs.

```nawia
fn main() {
  print(max(1, 2)
}
```

```text
error[E0103]: this `(` is never closed

  main.nwa:2:8

  2 |   print(max(1, 2)
    |        ^ it is opened here

  help: add the missing `)`

  2 |   print(max(1, 2))
    |                  ~
```

```nawia
fn main() {
  print(max(1, 2))
}
```

### E0104: a bracket too many, or the wrong one

This bracket closes nothing, or it has another shape than the one that it should close.

```nawia
fn main() {
  print([1, 2))
}
```

```text
error[E0104]: this should be a `]`, not a `)`

  main.nwa:2:14

  2 |   print([1, 2))
    |         -    ^ this is the wrong kind of bracket
    |         |
    |         it has to close this one

  help: write `]`

  2 |   print([1, 2])
    |              ~
```

```nawia
fn main() {
  print([1, 2])
}
```

### E0105: missing braces

The body of a function, a closure, an `if`, a `for` or a `while` always stands between `{` and `}`, even if it is short.

```nawia
fn check(age: Int) {
  if age < 18 print("too young")
}
```

```text
error[E0105]: the body of an `if` needs braces

  main.nwa:2:14

  2 |   if age < 18 print("too young")
    |              ^ a `{` is missing here

  help: put the body between `{` and `}`

  2 |   if age < 18 { print("too young") }
    |              ~~~                  ~~
```

```nawia
fn check(age: Int) {
  if age < 18 { print("too young") }
}
```

### E0106: missing comma

Values, parameters, fields and variants have commas between them, even if each one is on its own line. A comma after the last one is fine.

```nawia
struct Point {
  x: Float
  y: Float
}
```

```text
error[E0106]: a comma is missing

  main.nwa:2:11

  2 |   x: Float
    |           ^ it should come here

  help: add a comma

  2 |   x: Float,
    |           ~
```

```nawia
struct Point {
  x: Float,
  y: Float,
}
```

### E0107: `=` inside an expression

`=` gives a variable a new value, and `==` compares two values. Changing a variable is a statement of its own, so it can't be a part of a condition or of a call.

```nawia
fn check(x: Int) {
  if x = 5 { print("five") }
}
```

```text
error[E0107]: `=` doesn't compare two values

  main.nwa:2:8

  2 |   if x = 5 { print("five") }
    |        ^ this gives a variable a new value

  Giving a variable a new value is a statement of its own. It can't be a part
  of something else.

  help: to compare, write `==`

  2 |   if x == 5 { print("five") }
    |        ~~
```

```nawia
fn check(x: Int) {
  if x == 5 { print("five") }
}
```

### E0108: chained comparison

`a < b < c` would compare the result of `a < b`, which is `true` or `false`, with `c`. That is never what is meant, so it isn't allowed.

```nawia
fn is_digit(n: Int) -> Bool {
  0 <= n < 10
}
```

```text
error[E0108]: comparisons can't be chained

  main.nwa:2:10

  2 |   0 <= n < 10
    |     --   ^ this compares the result of the first comparison, which is a Bool
    |     |
    |     the first comparison

  help: compare twice, and join both with `&&`

  2 |   0 <= n && n < 10
    |         ~~~~~
```

```nawia
fn is_digit(n: Int) -> Bool {
  0 <= n && n < 10
}
```

### E0109: `and`, `or`, `not`

Nawia writes these as `&&`, `||` and `!`. Take care with `not`: it usually covers a whole comparison, while `!` covers only the value right after it.

```nawia
fn check(a: Bool, b: Bool) -> Bool {
  a and not b
}
```

```text
error[E0109]: Nawia writes "and" as `&&`

  main.nwa:2:5

  2 |   a and not b
    |     ^^^ this word has no meaning here

  help: write `&&`

  2 |   a && not b
    |     ~~

error[E0109]: Nawia writes "not" as `!`

  main.nwa:2:9

  2 |   a and not b
    |         ^^^ this word has no meaning here

  help: write `!`

  2 |   a and !b
    |         ~
```

```nawia
fn check(a: Bool, b: Bool) -> Bool {
  a && !b
}
```

### E0110: `null`

Nawia has no `null`, `nil` or `undefined`. A value that may be missing has the type `Option`, which is either `Some(value)` or `None`. The compiler makes sure that both cases are handled.

```nawia
fn find() -> Option<Int> {
  null
}
```

```text
error[E0110]: Nawia has no `null`

  main.nwa:2:3

  2 |   null
    |   ^^^^ this name doesn't exist

  A value that may be missing has the type `Option`. It is either
  `Some(value)` or `None`, and the compiler makes sure that you check which
  one.

  help: if the type is an `Option`, write `None`

  2 |   None
    |   ~~~~
```

```nawia
fn find() -> Option<Int> {
  None
}
```

### E0111: a word from another language

This word or symbol works in another language, but not in Nawia. The message names the Nawia way. Some examples: `const` is `let`, `let mut` is `var`, `function` and `def` are `fn`, `class` is `struct`, `elif` is `else if`, and `===` is `==`. Words such as `pub` can be left out, and so can the `new` in `new Point { x: 1.0 }` and the `f` in `f"{name}"`.

Some habits have no single word to swap. For `try` and `catch`, the message explains `Result`, `match` and `?`, which do that work in Nawia. For `new Point(1, 2)` it shows how to build a struct. A `switch (x)` is a `match x`.

```nawia
const size = 8

function double(x: Int) -> Int { x * 2 }
```

```text
error[E0111]: Nawia doesn't use `const`

  main.nwa:1:1

  1 | const size = 8
    | ^^^^^ `const` has no meaning here

  `let` gives a value a name for good. `var` makes a variable that can change.

  help: write `let`

  1 | let size = 8
    | ~~~

error[E0111]: functions start with `fn`

  main.nwa:3:1

  3 | function double(x: Int) -> Int { x * 2 }
    | ^^^^^^^^ `function` has no meaning here

  help: write `fn`

  3 | fn double(x: Int) -> Int { x * 2 }
    | ~~
```

```nawia
let size = 8

fn double(x: Int) -> Int { x * 2 }
```

### E0112: `++` and `--`

Nawia has no `++` and no `--`.

```nawia
fn main() {
  var count = 0
  count++
}
```

```text
error[E0112]: Nawia has no `++`

  main.nwa:3:8

  3 |   count++
    |        ^^ this has no meaning here

  help: to add one, write `+= 1`

  3 |   count += 1
    |        ~~~~~
```

```nawia
fn main() {
  var count = 0
  count += 1
}
```

### E0113: missing type

Every parameter of a function and every field of a struct needs a type. The type stands after the name. Only closures can leave it out, because the compiler can work it out from the place where they are used.

```nawia
fn add(a, b) -> Int {
  a + b
}
```

```text
error[E0113]: these parameters have no type

  main.nwa:1:8

  1 | fn add(a, b) -> Int {
    |        ^  - its type is missing

  help: write the type after the name, as in `a: Int`
```

```nawia
fn add(a: Int, b: Int) -> Int {
  a + b
}
```

### E0114: capital or lowercase letter

Types and variants start with a capital letter. Variables, functions, parameters and fields start with a lowercase letter or `_`. So the compiler and the reader can always tell them apart.

```nawia
struct point { X: Float }
```

```text
error[E0114]: the name of a struct has to start with a capital letter

  main.nwa:1:8

  1 | struct point { X: Float }
    |        ^^^^^ this starts with a lowercase letter

  Types and variants start with a capital letter, and everything else with a
  lowercase one. So it is always clear which is which.

  help: write `Point`

  1 | struct Point { X: Float }
    |        ~~~~~

error[E0114]: a field has to start with a lowercase letter

  main.nwa:1:16

  1 | struct point { X: Float }
    |                ^ this starts with a capital

  Types and variants start with a capital letter, and everything else with a
  lowercase one. So it is always clear which is which.

  help: write `x`

  1 | struct point { x: Float }
    |                ~
```

```nawia
struct Point { x: Float }
```

### E0115: a closure from another language

A closure looks like a function without a name.

```nawia
fn double_all(xs: Array<Int>) -> Array<Int> {
  xs.map(x => x * 2)
}
```

```text
error[E0115]: closures are written with `fn`

  main.nwa:2:12

  2 |   xs.map(x => x * 2)
    |            ^^ this is how another language writes them

  help: write it like this

  2 |   xs.map(fn(x) { x * 2 })
    |          ~~~~~ ~~     ~~
```

```nawia
fn double_all(xs: Array<Int>) -> Array<Int> {
  xs.map(fn(x) { x * 2 })
}
```

### E0116: a range as a value

A range such as `0..10` works only directly after `in`, and in patterns. It can't be stored in a variable.

```nawia
fn main() {
  let numbers = 0..3
  for n in numbers { print(n) }
}
```

```text
error[E0116]: a range can't be used as a value

  main.nwa:2:18

  2 |   let numbers = 0..3
    |                  ^^ this makes a range

  Ranges work only directly after `in`, as in `for i in 0..10`, and in
  patterns.

  help: to get a part of an array or a string, use `slice`, as in
  `names.slice(0, 3)`
```

```nawia
fn main() {
  for n in 0..3 { print(n) }
}
```

### E0117: empty braces in a string

In a string, `{` and `}` put a value into the text, so there has to be code between them. For plain braces, write `\{` and `\}`.

```nawia
let empty = "{}"
```

```text
error[E0117]: there is no code between these braces

  main.nwa:1:14

  1 | let empty = "{}"
    |              ^^ a value should be in here

  In a string, `{` and `}` put a value into the text, as in `"hello {name}"`.

  help: for plain braces in the text, write `\{` and `\}`

  1 | let empty = "\{\}"
    |              ~ ~
```

```nawia
let empty = "\{\}"
```

### E0118: this can't get a new value

On the left of `=` there has to be a variable, or a field or an element of one.

```nawia
fn size() -> Int { 1 }

fn main() {
  size() = 2
}
```

```text
error[E0118]: the result of a call can't get a new value

  main.nwa:4:3

  4 |   size() = 2
    |   ^^^^^^ this is not a variable

  Only a variable can change, or a field or an element of one: `x = 1`,
  `point.x = 1.0`, `names[0] = "Ada"`.

  help: to compare the two sides, write `==`. To store the value on the right,
  put a variable on the left
```

```nawia
fn main() {
  var size = 1
  size = 2
}
```

### E0119: code in the wrong place

Outside of functions there are only functions, structs, enums and constants. Inside of functions there are only statements. A `while` or a `for` has no value, so it can't stand where a value is needed.

```nawia
print("hello")
```

```text
error[E0119]: this code is outside of every function

  main.nwa:1:1

  1 | print("hello")
    | ^^^^^^^^^^^^^^ this would never run

  A program starts with the function `main`.

  help: put it into `fn main() { ... }`
```

```nawia
fn main() {
  print("hello")
}
```

### E0120: `? :`

Nawia has no `condition ? a : b`. An `if` has a value, so it does the same.

```nawia
fn sign(n: Int) -> String {
  n < 0 ? "minus" : "plus"
}
```

```text
error[E0120]: Nawia has no `? :`

  main.nwa:2:9

  2 |   n < 0 ? "minus" : "plus"
    |         ^ after a value, `?` passes an error on

  help: `if` has a value, so write `if condition { a } else { b }`
```

```nawia
fn sign(n: Int) -> String {
  if n < 0 { "minus" } else { "plus" }
}
```

### E0121: nested too deeply

Brackets and blocks can be nested about 100 deep, and a calculation can have about 200 steps. Code written by people stays far below that. If a program made this code, let it use variables for the parts.

```nawia
let x = (((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((1)))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))
```

```text
error[E0121]: this code is nested too deeply

  main.nwa:1:109

  1 | ...((((((((((((((((((((((((((((((((((((1)))))))))))))))))))))))))))))))))))...
    |                                       ^ the compiler gives up here

  help: split it up, with variables or functions for the parts
```

```nawia
let x = ((((1))))
```

### E0122: a type from another language

Types are written with their name and, if they hold other types, with those in `<` and `>`. An array of `Int` is `Array<Int>`, and an `Int` that may be missing is `Option<Int>`. Your own types and functions can't have type parameters yet.

```nawia
fn sum(numbers: Int[]) -> Int { 0 }
```

```text
error[E0122]: a type can't end with `[]`

  main.nwa:1:17

  1 | fn sum(numbers: Int[]) -> Int { 0 }
    |                 ^^^^^ this is how another language writes it

  help: write `Array<Int>`

  1 | fn sum(numbers: Array<Int>) -> Int { 0 }
    |                 ~~~~~~   ~
```

```nawia
fn sum(numbers: Array<Int>) -> Int { 0 }
```

### E0123: this is not a pattern

A pattern describes what a value looks like. It can be a number, a string, `true` or `false`, a range of numbers, a variant, a struct, a new name, or `_` for everything. It can't be a Float, because Floats are rounded and rarely exactly equal. Use a condition for those.

In a struct pattern, `..` stands for the fields that are not named, as in `Point { x, .. }`. The values of a variant have no names, so `Circle(..)` doesn't work. Write a `_` for each value: `Circle(_, _)`.

```nawia
fn describe(x: Float) -> String {
  match x {
    0.5 => "a half",
    _ => "something else",
  }
}
```

```text
error[E0123]: a pattern can't be a Float

  main.nwa:3:5

  3 |     0.5 => "a half",
    |     ^^^ this is a Float

  Calculations with Floats are rounded, so two of them are rarely exactly
  equal.

  help: compare with a condition: `x if x < 0.5 => ...`
```

```nawia
fn describe(x: Float) -> String {
  match x {
    n if n < 0.5 => "less than a half",
    _ => "a half or more",
  }
}
```

### E0124: a struct without all its fields

A value of a struct names every field and gives each one a value. There is no short form, and `..` can't copy the other fields.

```nawia
struct Point { x: Float, y: Float }

fn point(x: Float, y: Float) -> Point {
  Point { x, y }
}
```

```text
error[E0124]: the field `x` needs a value

  main.nwa:4:11

  4 |   Point { x, y }
    |           ^ there is no short form for this

  help: write the name and the value

  4 |   Point { x: x, y }
    |            ~~~

error[E0124]: the field `y` needs a value

  main.nwa:4:14

  4 |   Point { x, y }
    |              ^ there is no short form for this

  help: write the name and the value

  4 |   Point { x, y: y }
    |               ~~~
```

```nawia
struct Point { x: Float, y: Float }

fn point(x: Float, y: Float) -> Point {
  Point { x: x, y: y }
}
```

### E0125: nothing in a declaration

A struct needs at least one field, and an enum needs at least one variant. A variant that holds no values has no parentheses.

```nawia
enum Light { Red(), Green() }
```

```text
error[E0125]: a variant without values has no parentheses

  main.nwa:1:17

  1 | enum Light { Red(), Green() }
    |                 ^^ there is nothing in here

  Parentheses hold the values of a variant.

  help: leave them out

  1 | enum Light { Red, Green() }

error[E0125]: a variant without values has no parentheses

  main.nwa:1:26

  1 | enum Light { Red(), Green() }
    |                          ^^ there is nothing in here

  Parentheses hold the values of a variant.

  help: leave them out

  1 | enum Light { Red(), Green }
```

```nawia
enum Light { Red, Green }
```

### E0126: a `for` from another language

A `for` loop walks through a range, an array or a map. There is no form with a start, a condition and a step.

```nawia
fn main() {
  for (let i = 0; i < 10; i += 1) {
    print(i)
  }
}
```

```text
error[E0126]: a `for` loop walks through something

  main.nwa:2:7

  2 |   for (let i = 0; i < 10; i += 1) {
    |       ^^^^^^^^^^^^^^^^^^^^^^^^^^^ this is how another language counts

  It takes one item after the other, and has no counter of its own.

  help: to count, write `for i in 0..10 { ... }`. To walk through an array,
  write `for name in names { ... }`
```

```nawia
fn main() {
  for i in 0..10 {
    print(i)
  }
}
```

### E0127: tuples

More than one value in parentheses would be a tuple. Nawia has none. Use a struct, which also gives each value a name.

```nawia
fn middle() -> Float {
  let point = (1.0, 2.0)
  0.0
}
```

```text
error[E0127]: Nawia has no tuples

  main.nwa:2:15

  2 |   let point = (1.0, 2.0)
    |               ^^^^^^^^^^ more than one value in parentheses

  help: use a struct, which also gives each value a name, or an array
```

```nawia
struct Point { x: Float, y: Float }

fn middle() -> Point {
  Point { x: 1.0, y: 2.0 }
}
```

### E0128: a misspelled keyword

A word that has no meaning stands where only one keyword makes sense, and it looks almost like that keyword.

```nawia
fn main() {
  var count = 3
  whle count > 0 {
    count -= 1
  }
}
```

```text
error[E0128]: this looks like a misspelled `while`

  main.nwa:3:3

  3 |   whle count > 0 {
    |   ^^^^ `whle` has no meaning here

  help: did you mean `while`?

  3 |   while count > 0 {
    |   ~~~~~
```

```nawia
fn main() {
  var count = 3
  while count > 0 {
    count -= 1
  }
}
```

## Names

### E0201: unknown name

There is no variable, function or constant with this name at this place. Often it is a typo. A variable can be used from the line after its `let` or `var` to the end of the block around it.

```nawia
fn main() {
  let count = 3
  let next = cuont
}
```

```text
error[E0201]: there is nothing called `cuont` here

  main.nwa:3:14

  3 |   let next = cuont
    |              ^^^^^ not a known name

  help: did you mean `count`?

  3 |   let next = count
    |              ~~~~~
```

```nawia
fn next() -> Int {
  let count = 3
  count
}
```

### E0202: unknown type

There is no type with this name. Often it is a typo, or the name that another language uses. The types that are always there are in the [specification](SPEC.md#3-types).

```nawia
struct Player {
  name: Srting,
}
```

```text
error[E0202]: there is no type called `Srting`

  main.nwa:2:9

  2 |   name: Srting,
    |         ^^^^^^ not a type

  help: did you mean `String`?

  2 |   name: String,
    |         ~~~~~~
```

```nawia
struct Player {
  name: String,
}
```

### E0203: unknown variant

No enum has a variant with this name. To build a struct, its fields are needed as well: `Point { x: 1.0, y: 2.0 }`.

```nawia
enum Shape { Circle(Float), Square(Float) }

fn unit() -> Shape { Cirle(1.0) }
```

```text
error[E0203]: there is no variant called `Cirle`

  main.nwa:3:22

  3 | fn unit() -> Shape { Cirle(1.0) }
    |                      ^^^^^ no enum has this variant

  help: did you mean `Circle`?

  3 | fn unit() -> Shape { Circle(1.0) }
    |                      ~~~~~~
```

```nawia
enum Shape { Circle(Float), Square(Float) }

fn unit() -> Shape { Circle(1.0) }
```

### E0204: two things with the same name

Types share one set of names, and functions and constants another. In each of them, a name can be used only once. The same goes for the fields of a struct, the variants of an enum, and the variables in one block. The names of built-in types are taken too.

```nawia
struct Move { from: Int, to: Int }

enum Move { Left, Right }
```

```text
error[E0204]: there are two types called `Move`

  main.nwa:3:6

  1 | struct Move { from: Int, to: Int }
    |        ---- the first one is here
  2 |
  3 | enum Move { Left, Right }
    |      ^^^^ this name is already taken

  help: give one of them another name
```

```nawia
struct Move { from: Int, to: Int }

enum Direction { Left, Right }
```

### E0205: several variants with the same name

Two enums have a variant with this name. Write the full name, so that it is clear which one is meant. Patterns don't need that, because there the type is known.

```nawia
enum Light { Red, Green }

enum Wine { Red, White }

fn stop() -> Light { Red }
```

```text
error[E0205]: there are 2 variants called `Red`

  main.nwa:5:22

  1 | enum Light { Red, Green }
    |              --- this is `Light.Red`
  2 |
  3 | enum Wine { Red, White }
    |             --- this is `Wine.Red`
  4 |
  5 | fn stop() -> Light { Red }
    |                      ^^^ which one is meant?

  help: write the full name

  5 | fn stop() -> Light { Light.Red }
    |                      ~~~~~~~~~
```

```nawia
enum Light { Red, Green }

enum Wine { Red, White }

fn stop() -> Light { Light.Red }
```

### E0206: a function that a method hides

After a dot, built-in methods come before functions. So `name.length()` would never call this function. Give it another name.

This also goes for `to_string` on built-in types. Only your own structs and enums can have their own one (see E0213).

```nawia
fn length(name: String) -> Int { 0 }
```

```text
error[E0206]: String already has a method called `length`

  main.nwa:1:4

  1 | fn length(name: String) -> Int { 0 }
    |    ^^^^^^ this name is already taken

  `value.length()` would always call the method, and never this function.

  help: give the function another name
```

```nawia
fn width(name: String) -> Int { name.length() * 8 }
```

### E0207: this can't change

Only a `var` can change. A `let`, a parameter and everything outside of functions keep their values. This also goes for the parts of a value, such as the items of an array.

```nawia
fn count() -> Int {
  let count = 0
  count = 1
  count
}
```

```text
error[E0207]: `count` can't change, because it was made with `let`

  main.nwa:3:3

  2 |   let count = 0
    |       ----- it is declared here
  3 |   count = 1
    |   ^^^^^ this would change it

  help: to let it change, write `var`

  2 |   var count = 0
    |   ~~~
```

```nawia
fn count() -> Int {
  var count = 0
  count = 1
  count
}
```

### E0208: `break` or `continue` outside of a loop

These two words control the loop around them, so there has to be one. A closure is a function of its own: in it, they can't control a loop outside.

```nawia
fn main() {
  let is_done = true
  if is_done { break }
}
```

```text
error[E0208]: `break` works only in a loop

  main.nwa:3:16

  3 |   if is_done { break }
    |                ^^^^^ there is no loop around this

  help: to leave the function, write `return`
```

```nawia
fn main() {
  var count = 0
  while true {
    if count == 10 { break }
    count += 1
  }
}
```

### E0209: a missing or wrong `main`

A program starts with the function `main`. It takes no parameters, because nothing calls it with values. It returns nothing, or a `Result<Unit, E>`.

```nawia
fn main() -> Int {
  print("Hello")
  0
}
```

```text
error[E0209]: `main` can't return an Int

  main.nwa:1:14

  1 | fn main() -> Int {
    |              ^^^ nothing would use this

  `main` returns nothing, or a `Result<Unit, E>`. With an `Err`, the program
  prints the error and fails.

  help: leave the result type out, and `print` what the reader should see
```

```nawia
fn main() {
  print("Hello")
}
```

### E0210: a constant without a fixed value

A `let` outside of functions is a constant. Its value has to be known before the program runs. So it can have fixed values, operators on them and other constants, but no calls. It also can't need its own value, not even through other constants.

```nawia
let start = "Nawia".length()
```

```text
error[E0210]: a call can't be in a constant

  main.nwa:1:13

  1 | let start = "Nawia".length()
    |             ^^^^^^^^^^^^^^^^ this has to be a fixed value

  A `let` outside of functions is a constant. It can have fixed values,
  operators on them, and other constants.

  help: move the `let` into the function that needs it, or write a function
```

```nawia
let seconds = 60
let hour = 60 * seconds
```

### E0211: a struct that contains itself

To build such a struct, you would first need another one, and so on without an end. With an `Option`, an `Array` or an enum in between, it can stop somewhere.

```nawia
struct Person {
  name: String,
  friend: Person,
}
```

```text
error[E0211]: the struct `Person` contains itself

  main.nwa:3:11

  3 |   friend: Person,
    |           ^^^^^^ each Person needs another Person here

  To build one, you would first need another one, and so on without an end.

  help: use an `Option`, so that it can stop somewhere

  3 |   friend: Option<Person>,
    |           ~~~~~~~      ~
```

```nawia
struct Person {
  name: String,
  friend: Option<Person>,
}
```

### E0212: a constant that can't be worked out

It divides by zero, or the result is too big for an Int.

```nawia
let parts = 0
let size = 100 / parts
```

```text
error[E0212]: this constant divides by zero

  main.nwa:2:12

  2 | let size = 100 / parts
    |            ^^^^^^^^^^^ there is no such number

  help: divide by a number that is not zero
```

```nawia
let parts = 4
let size = 100 / parts
```

### E0213: a `to_string` of the wrong form

A struct or an enum can have its own `to_string`. Then `print`, `{ }` in strings and `value.to_string()` use it. For that it has to take one value of the type, and return a String.

```nawia
struct Money { cents: Int }

fn to_string(money: Money, sign: String) -> String { "{money.cents}{sign}" }
```

```text
error[E0213]: `to_string` has to take one value and return a String

  main.nwa:3:28

  3 | fn to_string(money: Money, sign: String) -> String { "{money.cents}{sign}" }
    |                            ^^^^^^^^^^^^ this doesn't fit

  It says how a struct or enum looks as text. `print` and `{ }` in strings use
  it too, so it always has the same form.

  help: write it like this, or give the function another name:
  `fn to_string(value: Money) -> String`
```

```nawia
struct Money { cents: Int }

fn to_string(money: Money) -> String { "{money.cents} cents" }
```

## Types

### E0301: wrong type

The value has another type than its place needs. The message shows what decided the type. Types never convert by themselves, but there are methods for it, such as `to_float` and `to_string`.

```nawia
fn half() -> Float {
  let half: Float = "0.5"
  half
}
```

```text
error[E0301]: this should be a Float, but it is a String

  main.nwa:2:21

  2 |   let half: Float = "0.5"
    |             -----   ^^^^^ this is a String
    |             |
    |             the type Float is written here

  help: a number has no quotes

  2 |   let half: Float = 0.5
    |                     ~~~
```

```nawia
fn half() -> Float {
  let half: Float = 0.5
  half
}
```

### E0302: a type that nothing decides

Most types are worked out from the code, also from code further down in the function. Here nothing says what the type is, so it has to be written.

```nawia
fn main() {
  let names = []
}
```

```text
error[E0302]: what does this array hold?

  main.nwa:2:15

  2 |   let names = []
    |               ^^ the type of its items is not clear

  Nothing in the code around it decides that.

  help: write the type, for example like this: `let names: Array<String> = []`
```

```nawia
fn no_names() -> Array<String> {
  let names: Array<String> = []
  names
}
```

### E0303: an operator on the wrong types

`+` `-` `*` `/` `%` work on two Ints or on two Floats, and `+` also joins two Strings. `<` and its relatives compare two numbers or two Strings. Both sides need the same type, and nothing converts by itself.

```nawia
fn main() {
  let sum = 1 + 2.5
}
```

```text
error[E0303]: `+` doesn't work on an Int and a Float

  main.nwa:2:15

  2 |   let sum = 1 + 2.5
    |             - ^ --- this is a Float
    |             |
    |             this is an Int

  Types never convert by themselves, not even numbers.

  help: turn the Int into a Float

  2 |   let sum = 1.to_float() + 2.5
    |              ~~~~~~~~~~~
```

```nawia
fn sum() -> Float {
  1.0 + 2.5
}
```

### E0304: unknown method

After a dot comes a field that holds a function, a built-in method, or a function whose first parameter has the type of the value. Here is none of them with this name.

```nawia
fn count(names: Array<String>) -> Int { names.lenght() }
```

```text
error[E0304]: Array<String> has no method called `lenght`

  main.nwa:1:47

  1 | fn count(names: Array<String>) -> Int { names.lenght() }
    |                                               ^^^^^^ not a method of Array<String>

  help: did you mean `length`?

  1 | fn count(names: Array<String>) -> Int { names.length() }
    |                                               ~~~~~~
```

```nawia
fn count(names: Array<String>) -> Int { names.length() }
```

### E0305: unknown field

The struct has no field with this name. Only structs have fields.

```nawia
struct Point { x: Float, y: Float }

fn height(p: Point) -> Float { p.z }
```

```text
error[E0305]: Point has no field called `z`

  main.nwa:3:34

  3 | fn height(p: Point) -> Float { p.z }
    |                                  ^ not a field of Point

  help: it has `x` and `y`
```

```nawia
struct Point { x: Float, y: Float }

fn height(p: Point) -> Float { p.y }
```

### E0306: too many or too few values

A call has to give exactly one value for each parameter, in the same order. The same goes for variants of an enum.

```nawia
fn add(a: Int, b: Int) -> Int { a + b }

fn three() -> Int { add(3) }
```

```text
error[E0306]: `add` takes 2 values, but gets 1

  main.nwa:3:26

  1 | fn add(a: Int, b: Int) -> Int { a + b }
    |    --- it is declared here
  2 |
  3 | fn three() -> Int { add(3) }
    |                          ^ missing: `b` (an Int)

  help: add a value for `b` (an Int)
```

```nawia
fn add(a: Int, b: Int) -> Int { a + b }

fn three() -> Int { add(1, 2) }
```

### E0307: calling something that is not a function

Only functions can be called. A variable hides a function with the same name.

```nawia
fn main() {
  let size = 3
  let twice = size(2)
}
```

```text
error[E0307]: this can't be called, because it is an Int

  main.nwa:3:15

  2 |   let size = 3
    |       ---- it is declared here
  3 |   let twice = size(2)
    |               ^^^^ this is not a function

  help: to multiply, write a `*` in front of the `(`. To use only the value,
  leave out the `( )` and what is in them
```

```nawia
fn twice() -> Int {
  let size = 3
  size * 2
}
```

### E0308: wrong types in `< >`

`Array` and `Option` take one type, and `Result` takes two. All other types take none.

```nawia
struct Team {
  players: Array,
}
```

```text
error[E0308]: Array needs to know what is in it

  main.nwa:2:12

  2 |   players: Array,
    |            ^^^^^ something is missing here

  help: write it like this: `Array<Int>`
```

```nawia
struct Team {
  players: Array<String>,
}
```

### E0309: a struct with missing or repeated fields

A struct literal names each field exactly once. If a value can be missing, make the field an `Option`.

```nawia
struct Point { x: Float, y: Float }

fn start() -> Point {
  Point { x: 0.0 }
}
```

```text
error[E0309]: a field of this Point has no value

  main.nwa:4:3

  1 | struct Point { x: Float, y: Float }
    |        ----- it is declared here
  ...
  4 |   Point { x: 0.0 }
    |   ^^^^^ missing: `y`

  Every field needs a value. If one can be missing, make it an `Option`.

  help: add `y: ...` between the braces
```

```nawia
struct Point { x: Float, y: Float }

fn start() -> Point {
  Point { x: 0.0, y: 0.0 }
}
```

### E0310: a Result or an Option that nobody looks at

A function that can fail says so with its result. If nothing looks at that, a failure goes by unseen.

```nawia
fn save(text: String) -> Result<Int, String> { Ok(text.length()) }

fn main() {
  save("hello")
}
```

```text
error[E0310]: nobody looks at this Result

  main.nwa:4:3

  3 | fn main() {
    |    ---- `main` has no result type, so it returns nothing
  4 |   save("hello")
    |   ^^^^^^^^^^^^^ this is a Result<Int, String>

  If it is an `Err`, the program would go on as if nothing had happened.

  help: use `match` to say what happens if it is an `Err`

  help: if it really doesn't matter, say so

  4 |   let _ = save("hello")
    |   ~~~~~~~~
```

Use `match` or `?`, or write `let _ =` to say that it doesn't matter.

```nawia
fn save(text: String) -> Result<Int, String> { Ok(text.length()) }

fn main() {
  match save("hello") {
    Ok(size) => print("saved {size} characters"),
    Err(problem) => print("not saved: {problem}"),
  }
}
```

### E0311: `?` on an Option in a function with a Result, or the other way round

`?` returns early from the function, so what it returns has to fit. It doesn't turn one kind into the other by itself.

```nawia
fn double(text: String) -> Result<Int, String> {
  let number = text.parse_int()?
  Ok(number * 2)
}
```

```text
error[E0311]: this `?` is on an Option<Int>, but the result has to be a Result<Int, String>

  main.nwa:2:32

  1 | fn double(text: String) -> Result<Int, String> {
    |                            ------------------- `double` says it returns a Result<Int, String>
  2 |   let number = text.parse_int()?
    |                                ^ this can't return early from here

  help: say which error it is if there is no value

  2 |   let number = text.parse_int().ok_or("there is no value")?
    |                                ~~~~~~~~~~~~~~~~~~~~~~~~~~~
```

`ok_or` turns an Option into a Result, and `ok` turns a Result into an Option and drops the error.

```nawia
fn double(text: String) -> Result<Int, String> {
  let number = text.parse_int().ok_or("not a number")?
  Ok(number * 2)
}
```

### E0312: a field and a function with the same name

After a dot, a field comes before a function with the same name. Here the field can't be called like this, but the function can. Write the function in front of its values.

```nawia
struct Plot { area: Float }

fn area(plot: Plot, scale: Float) -> Float { plot.area * scale }

fn big(plot: Plot) -> Float { plot.area(2.0) }
```

```text
error[E0312]: the field `area` can't be called, because it holds a Float

  main.nwa:5:36

  5 | fn big(plot: Plot) -> Float { plot.area(2.0) }
    |                                    ^^^^ this is the field `area` of Plot

  There is also a function called `area`. After a dot, fields come before
  functions, so the function was not used.

  help: to call the function, write it in front

  5 | fn big(plot: Plot) -> Float { area(plot, 2.0) }
    |                               ~~~~~~~~~~~~~~~
```

```nawia
struct Plot { area: Float }

fn area(plot: Plot, scale: Float) -> Float { plot.area * scale }

fn big(plot: Plot) -> Float { area(plot, 2.0) }
```

### E0313: printing a function

`print`, `to_string` and the `{ }` in strings work on all values that have no function inside.

```nawia
fn one() -> Int { 1 }

fn main() {
  print(one)
}
```

```text
error[E0313]: a function can't be printed

  main.nwa:4:9

  4 |   print(one)
    |         ^^^ this is a function `fn() -> Int`

  help: did you want to call it? Then add `( )`
```

```nawia
fn one() -> Int { 1 }

fn main() {
  print(one())
}
```

### E0314: comparing functions

There is no way to find out whether two functions always do the same. So `==` and `!=` don't work on functions, nor on values that have functions inside.

```nawia
fn one() -> Int { 1 }

fn two() -> Int { 2 }

fn same() -> Bool { one == two }
```

```text
error[E0314]: functions can't be compared

  main.nwa:5:21

  5 | fn same() -> Bool { one == two }
    |                     ^^^^^^^^^^ this compares a function `fn() -> Int` with another

  There is no way to find out whether two functions always do the same. So
  `==` and `!=` work only on values without functions in them.

  help: compare something that tells them apart, such as a name or a number
  that you keep next to each function
```

```nawia
fn one() -> Int { 1 }

fn same(n: Int) -> Bool { one() == n }
```

### E0315: a `for` over something else

A `for` loop walks through an array or a range.

```nawia
fn sum(n: Int) -> Int {
  var sum = 0
  for i in n { sum += i }
  sum
}
```

```text
error[E0315]: a `for` loop can't walk through this

  main.nwa:3:12

  3 |   for i in n { sum += i }
    |            ^ this is an Int

  A `for` loop walks through an array or a range such as `0..10`.

  help: to count up to this number, write a range

  3 |   for i in 0..n { sum += i }
    |            ~~~
```

```nawia
fn sum(n: Int) -> Int {
  var sum = 0
  for i in 0..n { sum += i }
  sum
}
```

### E0316: `[ ]` on something without items

`a[i]` picks an item of an array or the value for a key of a map. Other values, such as an `Int`, have no items. A `String` has characters, but a character can take several bytes, so `[ ]` can't pick one. Use `chars` first, or `slice`.

```nawia
fn start(word: String) -> String { word[0] }
```

```text
error[E0316]: a String has no items to pick with `[ ]`

  main.nwa:1:36

  1 | fn start(word: String) -> String { word[0] }
    |                                    ^^^^ this is a String

  A character can take several bytes, so finding one by its number means
  walking through the text.

  help: `chars` gives an array with all the characters

  1 | fn start(word: String) -> String { word.chars()[0] }
    |                                        ~~~~~~~~~~~
```

```nawia
fn start(word: String) -> String { word.chars()[0] }
```

### E0317: a map key of the wrong type

The keys of a map are Strings, Ints or Bools. For these, it is always clear when two keys are the same. A Float can be NaN, which is not even equal to itself, and structs can hold anything.

```nawia
fn heights() -> Map<Float, String> {
  [1.5: "short", 2.0: "tall"]
}
```

```text
error[E0317]: a map can't have keys of this type

  main.nwa:1:21

  1 | fn heights() -> Map<Float, String> {
    |                     ^^^^^ the keys would be a Float
  2 |   [1.5: "short", 2.0: "tall"]
    |    --- the keys would be a Float

  The keys of a map are Strings, Ints or Bools. A map finds a key by comparing
  it with the ones it has, and for these three types it is always clear when
  two are the same.

  help: a String works as a key for anything: `value.to_string()`
```

Any value can become a String key with `to_string`.

```nawia
fn heights() -> Map<String, String> {
  [1.5.to_string(): "short", 2.0.to_string(): "tall"]
}
```

### E0318: an endless type

The value would have to contain itself, such as an array that is one of its own items. Its type could never be written down.

```nawia
fn main() {
  var items = []
  items = [items]
}
```

```text
error[E0318]: the type of this would never end

  main.nwa:3:12

  3 |   items = [items]
    |            ^^^^^ this would have to contain itself

  An array can't be one of its own items, and the same goes for other values.
  Such a type would be `Array<Array<Array<...` without an end.

  help: give the new value a variable of its own, with `let`
```

```nawia
fn lists() -> Array<Array<Int>> {
  var items: Array<Array<Int>> = []
  items = [[1]]
  items
}
```

### E0319: a method on the wrong kind of values

Some methods need more than an array. `sorted` works on numbers and Strings, because only they have an order. For everything else there is `sorted_by`. `join` needs an `Array<String>`. `min` and `max` compare two numbers of the same type.

```nawia
fn line(numbers: Array<Int>) -> String { numbers.join(", ") }
```

```text
error[E0319]: `join` doesn't work on an Array<Int>

  main.nwa:1:50

  1 | fn line(numbers: Array<Int>) -> String { numbers.join(", ") }
    |                                                  ^^^^ this is used on an Array<Int>

  It joins Strings, and needs an Array<String>.

  help: turn each item into text first

  1 | fn line(numbers: Array<Int>) -> String { numbers.map(fn(item) { item.to_string() }).join(", ") }
    |                                                 ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
```

```nawia
fn line(numbers: Array<Int>) -> String {
  numbers.map(fn(n) { n.to_string() }).join(", ")
}
```

### E0320: `?` where it can't work

`?` gets the value out of an Option or a Result. If there is none, it returns the `None` or the `Err` from the function. So the function has to return an Option or a Result too. In a closure, the result of the closure counts.

```nawia
fn double(text: String) -> Int {
  text.parse_int()? * 2
}
```

```text
error[E0320]: `?` can't return `None`, because the result has to be an Int

  main.nwa:2:19

  1 | fn double(text: String) -> Int {
    |                            --- `double` says it returns an Int
  2 |   text.parse_int()? * 2
    |                   ^ this is on an Option<Int>

  help: handle it here with `match` or `unwrap_or`, or let the function return
  an Option<Int>
```

```nawia
fn double(text: String) -> Option<Int> {
  Some(text.parse_int()? * 2)
}
```

### E0321: `?` with another error type

The function returns a Result, but its error type is not the one of this value. Use `map_err` to turn one error into the other.

```nawia
enum Problem { Missing, Broken(String) }

fn read() -> Result<Int, String> { Err("no file") }

fn start() -> Result<Int, Problem> {
  let number = read()?
  Ok(number)
}
```

```text
error[E0321]: this `?` would return a String as the error, but it has to be a Problem

  main.nwa:6:22

  5 | fn start() -> Result<Int, Problem> {
    |               -------------------- `start` says it returns a Result<Int, Problem>
  6 |   let number = read()?
    |                      ^ the error here is a String

  help: turn one error into the other: `value.map_err(fn(error) { ... })?`
```

```nawia
enum Problem { Missing, Broken(String) }

fn read() -> Result<Int, String> { Err("no file") }

fn start() -> Result<Int, Problem> {
  let number = read().map_err(Broken)?
  Ok(number)
}
```

### E0322: the same key twice in a map

A map has one value for each key, so the first value would be lost.

```nawia
fn ages() -> Map<String, Int> {
  ["Ada": 36, "Alan": 41, "Ada": 37]
}
```

```text
error[E0322]: the key `"Ada"` is in this map twice

  main.nwa:2:27

  2 |   ["Ada": 36, "Alan": 41, "Ada": 37]
    |    -----                  ^^^^^ this is the second one
    |    |
    |    the first one is here

  A map has one value for each key, so the first value would be lost.

  help: leave one of them out
```

```nawia
fn ages() -> Map<String, Int> {
  ["Ada": 36, "Alan": 41]
}
```

### E0323: `for (key, value)` over something else

The two names stand for a key and its value, so this kind of `for` works only on the entries of a map. A map gives them with `entries()`.

```nawia
fn show(ages: Map<String, Int>) {
  for (name, age) in ages {
    print("{name} is {age}")
  }
}
```

```text
error[E0323]: `for (key, value)` works only on the entries of a map

  main.nwa:2:8

  2 |   for (name, age) in ages {
    |        ^^^^^^^^^     ---- this is a Map<String, Int>
    |        |
    |        these two names stand for a key and its value

  help: `entries` gives each key of a map with its value

  2 |   for (name, age) in ages.entries() {
    |                          ~~~~~~~~~~
```

```nawia
fn show(ages: Map<String, Int>) {
  for (name, age) in ages.entries() {
    print("{name} is {age}")
  }
}
```

### E0324: a `MapEntry` made or changed by hand

Only `entries()` makes a `MapEntry`, and its parts can't change: it is a copy of one key of a map with its value, and changing it would not change the map. Change the map itself.

```nawia
fn birthday(ages: Map<String, Int>) {
  var entries = ages.entries()
  entries[0].value += 1
}
```

```text
error[E0324]: the parts of a `MapEntry` can't change

  main.nwa:3:3

  3 |   entries[0].value += 1
    |   ^^^^^^^^^^^^^^^^ this would change it

  A MapEntry is a copy of one key of a map with its value. Changing it would
  not change the map.

  help: change the map itself: `map[key] = value`
```

```nawia
fn birthday(ages: Map<String, Int>) -> Map<String, Int> {
  var older = ages
  for (name, age) in ages.entries() {
    older[name] = age + 1
  }
  older
}
```

## Patterns

### E0401: a `match` that doesn't cover everything

A `match` needs an arm for every possible value. The message names one that was missed. An arm with a condition doesn't count, because the condition can be false. For "all other cases", write `_`.

```nawia
enum Light { Red, Yellow, Green }

fn can_go(light: Light) -> Bool {
  match light {
    Red => false,
    Green => true,
  }
}
```

```text
error[E0401]: this `match` doesn't cover `Yellow`

  main.nwa:4:3

  4 |   match light {
    |   ^^^^^^^^^^^ what should happen in this case?

  help: add the missing case. The `panic` is only there until you write the
  code

  6 |     Green => true,
    |                   ~
  7 |     Yellow => panic("not written yet"),
    |     ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
```

```nawia
enum Light { Red, Yellow, Green }

fn can_go(light: Light) -> Bool {
  match light {
    Red | Yellow => false,
    Green => true,
  }
}
```

### E0402: a pattern of the wrong type

The pattern is for values of another type, so it could never fit.

```nawia
fn name(number: Int) -> String {
  match number {
    "1" => "one",
    _ => "many",
  }
}
```

```text
error[E0402]: this pattern is for a String, but the value is an Int

  main.nwa:3:5

  2 |   match number {
    |         ------ this is an Int
  3 |     "1" => "one",
    |     ^^^ this can never fit

  help: write a number or a range, as in `0` or `1..10`
```

```nawia
fn name(number: Int) -> String {
  match number {
    1 => "one",
    _ => "many",
  }
}
```

### E0403: wrong number of values in a pattern

A pattern for a variant needs a pattern for each value in it. Write `_` for those that don't matter.

```nawia
enum Shape { Circle(Float), Rect(Float, Float) }

fn width(shape: Shape) -> Float {
  match shape {
    Circle(r) => r * 2.0,
    Rect(w) => w,
  }
}
```

```text
error[E0403]: `Rect` holds 2 values, but the pattern has 1

  main.nwa:6:5

  1 | enum Shape { Circle(Float), Rect(Float, Float) }
    |                             ------------------ it is declared here
  ...
  6 |     Rect(w) => w,
    |     ^^^^^^^ something is missing here

  help: write one pattern for each value. A `_` stands for a value that isn't
  needed: `Rect(_, _)`
```

```nawia
enum Shape { Circle(Float), Rect(Float, Float) }

fn width(shape: Shape) -> Float {
  match shape {
    Circle(r) => r * 2.0,
    Rect(w, _) => w,
  }
}
```

### E0404: names in a pattern that don't fit together

Each name can be in a pattern only once. If there is a `|`, both sides need the same names with the same types, because the code after the `=>` runs for both.

```nawia
enum Move { Left(Int), Right(Int), Stop }

fn steps(move: Move) -> Int {
  match move {
    Left(n) | Right(m) => n,
    Stop => 0,
  }
}
```

```text
error[E0404]: `n` is only on one side of the `|`

  main.nwa:5:10

  5 |     Left(n) | Right(m) => n,
    |          ^    -------- but not here
    |          |
    |          it is here

  The code after the `=>` runs for both sides, so both have to give it the
  same names.

  help: write `_` if the value isn't needed, or make two arms out of this one

error[E0404]: `m` is only on one side of the `|`

  main.nwa:5:21

  5 |     Left(n) | Right(m) => n,
    |     -------         ^ it is here
    |     |
    |     but not here

  The code after the `=>` runs for both sides, so both have to give it the
  same names.

  help: write `_` if the value isn't needed, or make two arms out of this one
```

```nawia
enum Move { Left(Int), Right(Int), Stop }

fn steps(move: Move) -> Int {
  match move {
    Left(n) | Right(n) => n,
    Stop => 0,
  }
}
```

## Warnings

A program with warnings can run. They are shown only if there are no errors.

### W0001: a value that nobody uses

The code works out a value, and then nothing happens with it. Often a `return` or a result type is missing, or `==` should be `=`.

```nawia
fn main() {
  var names = ["Maja", "Ada"]
  names.sorted()
  print(names.join(", "))
}
```

```text
warning[W0001]: this value is never used

  main.nwa:3:3

  3 |   names.sorted()
    |   ^^^^^^^^^^^^^^ this is an Array<String>, and it goes nowhere

  help: `sorted` doesn't change `names`. It gives a new value, so do something
  with that
```

```nawia
fn main() {
  var names = ["Maja", "Ada"]
  names = names.sorted()
  print(names.join(", "))
}
```

### W0002: a variable that is never used

Maybe another variable was used by mistake. If it is on purpose, start the name with `_`.

```nawia
fn area(width: Int, height: Int) -> Int {
  width * width
}
```

```text
warning[W0002]: the parameter `height` is never used

  main.nwa:1:21

  1 | fn area(width: Int, height: Int) -> Int {
    |                     ^^^^^^ nothing reads this

  help: if this is on purpose, say so

  1 | fn area(width: Int, _height: Int) -> Int {
    |                     ~
```

```nawia
fn area(width: Int, height: Int) -> Int {
  width * height
}
```

### W0003: a `var` that never changes

`var` is for variables that change. With `let`, a reader knows that the value stays the same.

```nawia
fn greet(name: String) {
  var greeting = "Hello"
  print("{greeting}, {name}!")
}
```

```text
warning[W0003]: `greeting` never changes

  main.nwa:2:7

  2 |   var greeting = "Hello"
    |       ^^^^^^^^ this keeps its first value

  help: `let` says so to everyone who reads this

  2 |   let greeting = "Hello"
    |   ~~~
```

```nawia
fn greet(name: String) {
  let greeting = "Hello"
  print("{greeting}, {name}!")
}
```

### W0004: code that can never run

The code before it always leaves, for example with `return` or `break`, or it is a `while true` loop without a `break`.

```nawia
fn double(number: Int) -> Int {
  return number * 2
  print("done")
}
```

```text
warning[W0004]: this code can never run

  main.nwa:3:3

  2 |   return number * 2
    |   ----------------- because this never goes on to the next line
  3 |   print("done")
    |   ^^^^^^^^^^^^^ the program never gets here

  help: remove this code, or move it to a place where it can run
```

```nawia
fn double(number: Int) -> Int {
  print("almost done")
  return number * 2
}
```

### W0005: an arm that can never run

The arms before it cover everything that this one is for. Often the order is wrong, or a variant is written with a lowercase letter, which makes it a new variable that fits everything.

```nawia
fn name(number: Int) -> String {
  match number {
    0 => "zero",
    _ => "many",
    1 => "one",
  }
}
```

```text
warning[W0005]: this arm can never run

  main.nwa:5:5

  4 |     _ => "many",
    |     - this already fits everything
  5 |     1 => "one",
    |     ^ the patterns before it cover this already

  help: remove this arm, or move it above the one that covers it
```

```nawia
fn name(number: Int) -> String {
  match number {
    0 => "zero",
    1 => "one",
    _ => "many",
  }
}
```

## Panics

A panic stops a running program, so it has no code. It means that the program has a bug. The message marks the expression that failed and shows the values in it.

| Message | What to do |
|---|---|
| this addition is too big for an Int | An `Int` holds whole numbers from -9223372036854775808 to 9223372036854775807. Check the size first, or use a `Float`. There are messages like this for all maths on `Int`s, and for numbers that are too small. |
| an Int can't be divided by zero | Check with `if` whether the number is 0. |
| the map doesn't have this key | If a key can be missing, use `get`, which returns an `Option`, or check with `contains_key`. `map[key] = value` adds a key, but `map[key] += 1` needs it to be there. |
| there is no item at index 3 | The first item is at index 0, so the last one is at the length minus 1. If an item can be missing, use `get`, which returns an `Option`. |
| a new item can't go to index 5 | `insert` takes an index from 0 to the length, which is the end. |
| there is no slice from 2 to 9 | Both numbers of `slice` can be from 0 to the length, and the first one can't be the bigger one. |
| an empty String has no code point | Check the text with `is_empty` first. |
| this power is too big for an Int | `pow` on an `Int` gives an `Int`. For big results, turn the number into a `Float` first. There is a message like this for `abs` too: the smallest `Int` has no positive twin. |
| an Int can't be raised to a negative power | The result would be a fraction. Use `x.to_float().pow(-2.0)`. |
| NaN can't become an Int | NaN comes out of maths that has no answer, such as `0.0 / 0.0`. Check with `is_nan` before `to_int`. |
| this Float is too big for an Int | `to_int` works for numbers from -9223372036854775808 to 9223372036854775807. Check the size first. |
| `to_fixed` writes from 0 to 100 digits behind the point | Give `to_fixed` a number from 0 to 100. |
| this String would be too long | A `String` holds up to 2147483647 bytes. `repeat` asked for more. |
| calls are nested too deeply | Most often, a function calls itself without an end. It needs a case where it stops. |

Two panics have a message that the program chooses: `panic(message)`, and `expect(message)` on a `None` or an `Err`.

## Messages without a `help:` line

Every code has messages with a `help:` line, and a test checks that this page shows one for each. A message has none only if the compiler can't know what was meant. Then a suggestion would be a guess, or it would say the first line again in other words. These are all such cases:

| Code | The case | Why nothing is suggested |
|---|---|---|
| E0101 | A value is missing after a `=`, as in `let x =`. | Only the writer knows the value. |
| E0301 | A value of the wrong type goes to a function that is a value itself, as in `f(true)`, or to a method whose types come from the value before the dot, as in `[1].first().unwrap_or("a")`. | The first line names the type that is needed, and the marks show what decided it. No part of the code is written down as a type that could be changed instead. |
| E0303 | An operator is used on values that nothing similar works on, as in `"ab" * "c"`, `-"a"` or `true < false`. | No operator or method does what the code may have meant. The explanation says what the operator works on. |
| E0305 | A field is read from a value that is not a struct, as in `n.x` for an `Int`. | The value has no fields at all, so there is no name to offer. |
| E0315 | A `for` walks through a value that holds nothing to walk through, such as a `Bool`. | An `Int` can become a range and a `String` an array of characters, but there is no such step for these. |
| E0316 | `[ ]` is used on a value without items, such as an `Int`. | There is nothing in it to pick. |

Panics have no code. Many of them, such as a missing key or a division by zero, end with a `help:` line too.
