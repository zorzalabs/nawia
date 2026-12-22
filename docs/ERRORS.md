# Error codes

Every message of the compiler has a code, such as `E0001`. This page has an entry for each one: what it means, an example, and a way to fix it.

The codes are grouped: `E00xx` is about single words, numbers and characters, `E01xx` about the structure of the code, `E02xx` about names, `E03xx` about types, `E04xx` about patterns, and `E05xx` about compiling to WebAssembly. Warnings start with `W`.

When the same habit from another language shows up many times in a file, such as semicolons, it is reported once. The message marks the first few places, and the fix covers all of them.

## Words, numbers and characters

### E0001: a string never ends

A string has to end on the line where it starts.

```nawia
fn main() {
  print("hello)
}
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

For a plain backslash, write two.

```nawia
let path = "C:\\docs"
```

### E0005: bad Unicode escape

`\u{...}` is the character with that number in Unicode. The number is written in hex, with one to six digits, and the braces are required.

```nawia
let skull = "\u1F480"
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

```nawia
let half = 0.5
let big = 1_000
```

### E0007: number too big

An `Int` holds whole numbers from -9223372036854775808 to 9223372036854775807. The biggest `Float` is about 1.8e308.

```nawia
let stars = 200000000000000000000000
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

The message suggests a replacement when there is one. For example, "and" is `&&`.

```nawia
let both = true && false
```

### E0009: lookalike character

The character looks like one that Nawia uses, or is another way to write it, but it is a different character. Invisible characters and special spaces belong here too. They often come along when code is copied from a web page or a document.

```nawia
let width = 80 – 2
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

```nawia
let zolw = "żółw"
```

### E0011: semicolon

Nawia doesn't use semicolons. A statement ends where its line ends.

```nawia
let width = 40;
let height = 20;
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

```nawia
fn find() -> Option<Int> {
  None
}
```

### E0111: a word from another language

This word or symbol works in another language, but not in Nawia. The message names the Nawia way. Some examples: `const` is `let`, `let mut` is `var`, `function` and `def` are `fn`, `class` is `struct`, `elif` is `else if`, and `===` is `==`. Words such as `pub` can be left out.

```nawia
const size = 8

function double(x: Int) -> Int { x * 2 }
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

```nawia
let x = ((((1))))
```

### E0122: a type from another language

Types are written with their name and, if they hold other types, with those in `<` and `>`. An array of `Int` is `Array<Int>`, and an `Int` that may be missing is `Option<Int>`. Your own types and functions can't have type parameters yet.

```nawia
fn sum(numbers: Int[]) -> Int { 0 }
```

```nawia
fn sum(numbers: Array<Int>) -> Int { 0 }
```

### E0123: this is not a pattern

A pattern describes what a value looks like. It can be a number, a string, `true` or `false`, a range of numbers, a variant, a struct, a new name, or `_` for everything. It can't be a Float, because Floats are rounded and rarely exactly equal. Use a condition for those.

```nawia
fn describe(x: Float) -> String {
  match x {
    0.5 => "a half",
    _ => "something else",
  }
}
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

```nawia
struct Person {
  name: String,
  friend: Option<Person>,
}
```

## Types

### E0212: a constant that can't be worked out

It divides by zero, or the result is too big for an Int.

```nawia
let parts = 0
let size = 100 / parts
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

```nawia
struct Money { cents: Int }

fn to_string(money: Money) -> String { "{money.cents} cents" }
```

### E0301: wrong type

The value has another type than its place needs. The message shows what decided the type. Types never convert by themselves, but there are methods for it, such as `to_float` and `to_string`.

```nawia
fn half() -> Float {
  let half: Float = "0.5"
  half
}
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

```nawia
fn count(names: Array<String>) -> Int { names.length() }
```

### E0305: unknown field

The struct has no field with this name. Only structs have fields.

```nawia
struct Point { x: Float, y: Float }

fn height(p: Point) -> Float { p.z }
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

```nawia
fn sum(n: Int) -> Int {
  var sum = 0
  for i in 0..n { sum += i }
  sum
}
```

### E0316: `[ ]` on something without items

`a[i]` picks an item of an array. For the characters of a String, use `chars` first, or `slice`.

```nawia
fn start(number: Int) -> Int { number[0] }
```

```nawia
fn start(numbers: Array<Int>) -> Int { numbers[0] }
```

### E0317: a map key of the wrong type

The keys of a map are Strings, Ints or Bools. For these, it is always clear when two keys are the same. A Float can be NaN, which is not even equal to itself, and structs can hold anything.

```nawia
fn heights() -> Map<Float, String> {
  [1.5: "short", 2.0: "tall"]
}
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
