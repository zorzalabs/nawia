# The Nawia language

Status: **version 0.1, reviewed.** Details may still change until version 1.0.

Nawia is a small, statically typed, general purpose language. This document says what programs mean. [DESIGN.md](DESIGN.md) says how the compiler works.

Three ideas guide the choices:

1. **If a mistake can be caught, catch it, and explain it.** When two designs are equally nice to write, we take the one with better error messages.
2. **No surprises.** No null, no exceptions, no hidden conversions, and a value never changes behind your back.
3. **Small.** One obvious way to do a thing.

## 1. A quick look

```nawia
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

fn main() {
  let shapes = [
    Circle(Point { x: 0.0, y: 0.0 }, 2.0),
    Rect(Point { x: 0.0, y: 0.0 }, Point { x: 3.0, y: 4.0 }),
  ]
  var total = 0.0
  for s in shapes {
    total += area(s)
  }
  print("total: {total}")
}
```

## 2. Source text

A program is one UTF-8 file with the extension `.nwa`. There are no modules in version 1.

**Comments** start with `//` and run to the end of the line. `///` before a declaration is its documentation, which editors show on hover. Four or more slashes are an ordinary comment. There are no block comments.

**Names.** Values (variables, functions, fields) start with a lowercase letter or `_`. Types and enum variants start with an uppercase letter. This is a rule, not a style tip. It lets the compiler see that a misspelled variant in a `match` is a mistake and not a new variable that matches everything. Names use ASCII letters, digits and `_`. Strings and comments can hold any Unicode.

**Keywords:** `break` `continue` `else` `enum` `false` `fn` `for` `if` `in` `let` `match` `return` `struct` `true` `var` `while`

**Numbers.** `42`, `1_000_000`, `0xff`, `0b1010` are `Int`. `3.14`, `1.0`, `2.5e-3`, `1e9` are `Float`. A decimal point needs a digit on both sides, so `0..10` is always a range. An `_` has to stand between two digits. Hex digits and the `e` can be uppercase, but `0x` and `0b` can't. Zeros at the start change nothing. A number that is too big for its type is an error.

**Strings** use double quotes and stay on one line. Escapes: `\n` `\t` `\r` `\"` `\\` `\{` `\}` `\0` `\u{1F480}`, where the last one takes one to six hex digits. A `{` starts an interpolation: any expression, up to the matching `}`, including one with its own strings, but all on the same line. A `}` with no opening brace is an ordinary character.

```nawia
fn greet(names: Array<String>) {
  print("hello {names.join(", ")}, you are {names.length()} people")
}
```

### Newlines

There are no semicolons. A newline ends a statement, with these exceptions:

1. Inside `( )` and `[ ]` newlines mean nothing. A `{ }` block inside them brings the normal rules back.
2. A statement continues if the line ends where it can't be complete, for example after an operator, a comma or `=`.
3. A statement continues if the next line starts with `.`, `else`, or a binary operator other than `-`.

A line that starts with `-`, `(` or `[` always begins a new statement. When that was not the intention, the first line's value is unused, and the compiler points that out (§6).

```nawia
fn adults(people: Array<Person>) -> Array<String> {
  people
    .filter(fn(p) { p.age >= 18 })
    .map(fn(p) { p.name })
}

struct Person { name: String, age: Int }
```

Two statements on one line are an error. `return` takes a value only if it starts on the same line.

## 3. Types

| Type | Values |
|---|---|
| `Int` | 64-bit signed whole numbers |
| `Float` | 64-bit IEEE 754 numbers |
| `Bool` | `true`, `false` |
| `String` | Unicode text, immutable |
| `Unit` | only `()`, the result of code that has nothing to return |
| `Array<T>` | a growable list of `T` |
| `Map<K, V>` | values of type `V`, each stored under a key of type `K` |
| `MapEntry<K, V>` | one key of a map with its value |
| `Option<T>` | `Some(value)` or `None` |
| `Result<T, E>` | `Ok(value)` or `Err(error)` |
| `fn(A, B) -> C` | functions and closures |
| structs and enums | declared by the program |

There is no null. Something that may be missing is an `Option`. Something that may fail is a `Result`.

Types never convert by themselves. `1 + 2.0` is an error that suggests `1.to_float()`.

Only the built-in types take type parameters in version 1. Generic functions, structs and enums are planned for later. `<` and `>` appear as type brackets only where a type is expected, so they never clash with comparison.

### Structs

```nawia
struct Account { owner: String, balance: Int }

fn open(owner: String) -> Account {
  Account { owner: owner, balance: 0 }
}
```

A struct has at least one field. A literal names every field once, in any order. There is no `{ owner }` short form in literals: `Name { field:` then always means a struct literal, and an `if` condition can hold one without extra rules.

### Enums

A variant has no data, or one or more unnamed values. Enums may be recursive.

```nawia
enum Json {
  Null,
  Boolean(Bool),
  Number(Float),
  Text(String),
  List(Array<Json>),
  Object(Map<String, Json>),
}
```

A variant is used by its bare name (`Number(1.0)`) or its full name (`Json.Number(1.0)`). If two enums share a variant name, the bare name is an error outside patterns, and the message shows the full names. In a pattern the type is known, so the bare name always works. A variant with data is also a function: `numbers.map(Number)`.

A struct that contains itself directly could never be built, so it is an error. Go through `Option`, `Array`, `Map` or an enum.

### Maps

```nawia
fn count_words(words: Array<String>) -> Map<String, Int> {
  var counts: Map<String, Int> = [:]
  for word in words {
    counts[word] = counts.get(word).unwrap_or(0) + 1
  }
  counts
}

fn ages() {
  let ages = ["Ada": 36, "Alan": 41]
  for (name, age) in ages.entries() {
    print("{name} is {age}")
  }
}
```

- `["a": 1, "b": 2]` is a map, and `[:]` is the empty one.
- **Keys are `String`, `Int` or `Bool`.** Any other key type is an error that says so. Values can have any type.
- `map[key] = value` adds the key or replaces its value.
- `map.get(key)` returns an `Option<V>`. `map[key]` gives the value itself and panics if the key is missing, like an array index. So does changing something inside a value, as in `map[key] += 1`.
- A map remembers the order in which keys were added. Replacing a value keeps the key's place. Removing a key and adding it again moves it to the end.
- Two maps are equal if they hold the same keys with equal values, in any order.
- Writing the same literal key twice in a map literal is an error. If two computed keys turn out equal, the later value wins.
- `for` doesn't walk a map directly. The error suggests `entries()`, `keys()` or `values()`.
- `map.entries()` gives an `Array<MapEntry<K, V>>` in the map's order. A `MapEntry` behaves like a struct with the fields `key` and `value`, but only `entries()` makes one: it can't be written as a literal. Its fields can't change either, because changing a copy would not change the map. `for (k, v) in` takes entries apart (§5).
- `entries()`, `keys()`, `values()` and `each` see the map as it was when they started. Changing the map inside the loop changes nothing that the loop sees.

## 4. Declarations

A program is a list of `fn`, `struct`, `enum` and constant declarations, in any order. Names of types share one scope, and names of functions and constants another. Declaring a name twice is an error, except for `to_string` (§8).

**Functions** always state their parameter types. `-> T` states the result type, and leaving it out means `Unit`. The body's last expression is the result.

```nawia
fn gcd(a: Int, b: Int) -> Int {
  if b == 0 { a } else { gcd(b, a % b) }
}
```

Parameters can't be assigned to.

**Constants** are top level `let`s. Their value is a literal, or operators on literals and other constants. Arrays, structs and variants of such values are fine too. Calls, functions and text with `{...}` in it are not. The compiler works constants out, so one that overflows or divides by zero is an error.

```nawia
let width = 40
let cells = width * 20
```

**Entry point.** Running a program calls `main`. It takes no parameters and returns `Unit` or `Result<Unit, E>`.

## 5. Expressions

Almost everything is an expression: blocks, `if` and `match` have values.

### Operators

From tightest to loosest:

| Level | Operators | Notes |
|---|---|---|
| 8 | `f(x)` `a[i]` `a.b` `a?` | postfix |
| 7 | `-a` `!a` | prefix |
| 6 | `*` `/` `%` | left to right |
| 5 | `+` `-` | left to right |
| 4 | `<` `<=` `>` `>=` `==` `!=` | can't be chained |
| 3 | `&&` | short circuit |
| 2 | `\|\|` | short circuit |
| 1 | `a..b` `a..=b` | only in `for` and patterns |

- `+ - * /` work on two `Int`s or two `Float`s, `%` likewise. `+` also joins two `String`s.
- `Int` `/` rounds toward zero, and `%` takes the sign of the left side.
- `< <= > >=` work on two `Int`s, `Float`s or `String`s. Strings compare by Unicode code point.
- `==` and `!=` work on two values of the same type and compare contents, through arrays, maps, structs and enums. Functions can't be compared. `Float` follows IEEE 754, so NaN is not equal to itself.
- `a < b < c` is an error that suggests `a < b && b < c`.

**`Int` overflow and dividing an `Int` by zero stop the program** with a panic (§9). They never wrap around silently. `Float` maths never panics.

### Order of evaluation

Left to right, always: the function before its arguments, arguments in order, the left operand before the right. In `"{a} {b}"`, `a` becomes text before `b` is worked out.

### Blocks

`{ ... }` runs its statements and has the value of its last expression, or `()` if it ends with a statement or is empty.

### if, while, for

```nawia
fn collatz(start: Int) -> Int {
  var n = start
  var steps = 0
  while n != 1 {
    n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 }
    steps += 1
  }
  steps
}

fn countdown() {
  for i in 0..3 { print(3 - i) }
  for word in ["lift", "off"] { print(word) }
}
```

Conditions must be `Bool`; there is no "truthy". Braces are required, parentheses are not. An `if` without `else` has the value `()`.

`a..b` stops before `b`, and `a..=b` includes it. `for` over an array walks the array as it was when the loop started. `break` and `continue` work in both loops. Loops have the value `()`.

**A `while true` without a `break` never ends**, so it has no value at all, like `return` or `panic(...)`. Code after it can never run, which is a warning. A function whose body ends with such a loop doesn't need to give a value:

```nawia
fn first_power_above(limit: Int) -> Int {
  var power = 1
  while true {
    if power > limit { return power }
    power *= 2
  }
}
```

Only the literal `true` counts, and only a `break` that belongs to this loop, not one in a loop inside of it.

`for (k, v) in entries` walks an array of `MapEntry` values and names the key and the value of each one. Either name can be `_`. This form works only for map entries, so it is an error for a range or any other array. There are no tuples in version 1.

### match

```nawia
fn describe(n: Int) -> String {
  match n {
    0 => "zero",
    1 | 2 | 3 => "a few",
    4..=99 => "many",
    n if n < 0 => "less than nothing",
    _ => "too many to count",
  }
}
```

Arms are tried from top to bottom. They are separated by a comma or a newline.

Patterns:

| Pattern | Matches |
|---|---|
| `_` | anything |
| `name` | anything, and names it |
| `42` `-1` `"hi"` `true` | an equal `Int`, `String` or `Bool` |
| `1..10` `1..=10` | an `Int` in the range |
| `Circle(p, r)` `None` | that variant |
| `Point { x: px, y }` | a struct; `y` is short for `y: y`; end with `..` to skip the other fields |
| `A \| B` | either; both sides must bind the same names with the same types |

**A `match` must cover every case.** If it doesn't, the error names a value that was missed. An arm that can never run is a warning. An arm with a guard (`if ...`) doesn't count as covering anything. `Float` patterns are not allowed, because equality on floats is rarely what you want.

### Closures

```nawia
fn make_adder(n: Int) -> fn(Int) -> Int {
  fn(x) { x + n }
}

fn count_long(words: Array<String>) -> Int {
  var count = 0
  words.each(fn(w) {
    if w.length() > 8 { count += 1 }
  })
  count
}
```

A closure is `fn(params) { body }`, with an optional `-> T`. Parameter types may be left out when the context decides them, as in `words.each(...)`. Otherwise write them: `let double = fn(x: Int) { x * 2 }`.

A closure can use the variables around it. It shares a captured `var` with the code around it: both see each other's changes. This is the only shared mutable state in the language. `return` in a closure returns from the closure.

### The `?` operator

`e?` on a `Result` gives the value inside `Ok`, or returns the `Err` from the current function at once. The function must return a `Result` with the same error type; use `map_err` to convert. In the same way, `?` on an `Option` returns `None` early from a function that returns an `Option`.

The two don't mix by themselves. The error names both types, points at the function's result type, and suggests the conversion:

| `?` on | in a function returning | write |
|---|---|---|
| `Option<T>` | `Result<_, E>` | `value.ok_or(error)?` |
| `Result<T, E>` | `Option<_>` | `value.ok()?`, which drops the error |
| either | anything else | handle it with `match` or `unwrap_or`, or change the result type |

Inside a closure, the closure's own result type counts.

```nawia
enum BankError {
  NotEnough(Int),
  BadAmount(Int),
}

fn withdraw(account: Account, amount: Int) -> Result<Account, BankError> {
  if amount <= 0 { return Err(BadAmount(amount)) }
  if amount > account.balance {
    return Err(NotEnough(amount - account.balance))
  }
  var updated = account
  updated.balance -= amount
  Ok(updated)
}

fn pay_twice(account: Account, amount: Int) -> Result<Account, BankError> {
  let once = withdraw(account, amount)?
  withdraw(once, amount)
}
```

## 6. Statements

**`let name = value`** names a value for good. **`var name = value`** makes a variable that can change. Both accept a type: `let names: Array<String> = []`. To run something and drop the value, write `let _ = value`.

The type of a local is worked out from its value and, when that isn't enough, from how it is used later in the function. `var xs = []` followed by `xs.push(1)` makes `xs` an `Array<Int>`. If nothing decides the type, the compiler asks for one. Inference never crosses function boundaries.

Declaring the same name twice in one scope is an error. An inner block may reuse an outer name. A function's parameters and its body are one scope.

**Assignment** is a statement, not an expression, so `if x = 5` is an error that suggests `==`. The target is a `var`, or a field or element reached from one: `grid[y][x] = true`, `player.pos.x += 1.0`. Also: `+=` `-=` `*=` `/=` `%=`. The index expressions run first, then the right side, then the write with its bounds check. For `a += b` the old value of `a` is read before `b` runs, and index expressions run once.

**Unused values.** A statement that is an expression should have type `()`. If it has another type, its value is lost:

- An unused `Result` or `Option` is an **error**. A failure or a missing value was ignored, and that is how bugs hide.
- Any other unused value is a **warning**. It often means a forgotten `return`, or a `==` meant as `=`.

`let _ = value` drops any value on purpose, with no message. The last expression of a block counts as unused when the block should give `()`, as in a function without a result type. The REPL skips this check, since it prints every value.

**Other warnings:** a local that is never used (start its name with `_` to say it's on purpose), a `var` that never changes, and code that can never run. Warnings don't stop the program.

### Calls with a dot

`value.name(args)` is looked up in this order:

1. A struct field called `name`. The call runs the function stored in that field.
2. A built-in method of the value's type, such as `length` on arrays.
3. A function called `name` whose first parameter has the value's type. Then `value.name(args)` means `name(value, args)`.

The first one found is used. So any function can be used like a method, and there is no separate syntax for methods:

```nawia
fn deposit(account: Account, amount: Int) -> Account {
  var updated = account
  updated.balance += amount
  updated
}

fn demo() -> Account {
  open("Weles").deposit(50).deposit(20)
}
```

**When a field and a function share a name, the field wins.** If the call then fails, because the field holds no function or takes other arguments, and the function would have accepted the call, the error says so and shows how to call it:

```
error[E0312]: the field `area` can't be called, because it holds a Float

  shapes.nwa:9:14

  9 |   print(plot.area(2.0))
    |              ^^^^ this is the field `area` of Plot

  There is also a function called `area`. After a dot, fields come before
  functions, so the function was not used.

  help: to call the function, write it in front

  9 |   print(area(plot, 2.0))
    |         ~~~~~~~~~~~~~~~
```

Declaring a function that a built-in method would always hide is an error. The one exception is `to_string` for your own structs and enums, which replaces the built-in one (§8).

## 7. Values and copies

**Structs, arrays, maps and every other value behave as if they were copied** when they are assigned, passed, returned, or put in another value. Changing one never changes another:

```nawia
fn copies() {
  let before = [1, 2, 3]
  var after = before
  after.push(4)
  print(before)  // [1, 2, 3]
  print(after)   // [1, 2, 3, 4]
}
```

It follows that `let` means the whole value is fixed, not just the name, and that a function can't change its caller's data. It returns a new value instead.

This is cheap. Assigning or passing a value never copies its contents, however big it is. Both names share the same memory until one side changes, and only then is a copy made (copy on write).

Memory is managed automatically. Programs can't see when it is freed.

## 8. Standard library

Functions:

| Name | What it does |
|---|---|
| `print(value)` | writes any printable value and a newline |
| `panic(message)` | stops the program (§9) |
| `min(a, b)` `max(a, b)` | on two `Int`s or two `Float`s; if one is NaN, so is the result |

Printing, interpolation and `to_string()` agree. They work on every type that contains no function. Text prints as it is, but has quotes inside another value: `["a", "b"]`, `Point { x: 1.0, y: 2.0 }`, `Circle(Point { x: 0.0, y: 0.0 }, 2.0)`, `["a": 1]`, `[:]`, `MapEntry { key: "a", value: 1 }`. Between these quotes, `"`, `\`, newlines, tabs, carriage returns and the character 0 are written as escapes. A `Float` prints with the fewest digits that read back as the same number, and always looks like a `Float`: `1.0`, `0.1`, `1e16`, `NaN`, `inf`.

Methods. A star marks the ones that change the array or map in place, so they need a `var`:

| Type | Methods |
|---|---|
| `Int` | `abs` `pow` `to_float` `to_string` |
| `Float` | `abs` `floor` `ceil` `round` `trunc` `sqrt` `pow` `exp` `ln` `sin` `cos` `tan` `atan2` `is_nan` `to_int` `to_string` `to_fixed(digits)` |
| `Bool` | `to_string` |
| `String` | `length` `is_empty` `chars` `slice(from, to)` `contains` `starts_with` `ends_with` `index_of` `split` `trim` `replace` `repeat` `to_upper` `to_lower` `lines` `parse_int` `parse_float` `code_point` |
| `Array<T>` | `length` `is_empty` `get` `first` `last` `push`* `pop`* `insert`* `remove`* `clear`* `map` `filter` `each` `fold` `any` `all` `find` `index_of` `contains` `slice` `concat` `reversed` `sorted` `sorted_by` `join` |
| `Map<K, V>` | `length` `is_empty` `get` `contains_key` `remove`* `clear`* `keys` `values` `entries` `each` |
| `Option<T>` | `is_some` `is_none` `unwrap_or` `map` `and_then` `ok_or` `expect(message)` |
| `Result<T, E>` | `is_ok` `is_err` `unwrap_or` `map` `map_err` `and_then` `ok` `expect(message)` |

Constant: `pi`.

A program may declare a function or constant with the same name as one of these. Its own version wins.

Notes:

- `a[i]` panics if `i` is outside the array. `a.get(i)` returns an `Option<T>` instead. Indexes start at 0.
- Strings have no `s[i]`. `length`, `slice` and `index_of` count Unicode code points, and `chars()` gives an array of one-character strings. `"a".code_point()` is 97, and it panics on an empty string.
- `parse_int`, `parse_float`, `index_of`, `find`, `first`, `last` and `pop` return an `Option`.
- `pop` returns an `Option`, so using it only to drop the last item is written `let _ = xs.pop()`. `push`, `insert`, `remove` and `clear` return `()`.
- `remove(index)` panics if the index is outside the array. `remove(key)` on a map does nothing if the key is missing.
- `keys`, `values` and `entries` give arrays in the map's order. `each` on a map takes a function of the key and the value.
- `slice(from, to)` starts at `from` and stops before `to`. It panics unless `0 <= from <= to <= length`.
- `insert(index, item)` panics unless the index is from 0 to the length, which is the end.
- `parse_int` reads digits with an optional sign. `parse_float` also reads a fraction and an exponent, written as in a program. Anything else gives `None`, also spaces and numbers that don't fit.
- `expect(message)` panics with that message if there is no value. For a `Result`, the panic also shows the error.
- `abs` and `pow` on an `Int` panic if the result doesn't fit. `pow` also panics if the exponent is negative. `0.pow(0)` is 1.
- `floor`, `ceil`, `round` and `trunc` give a `Float`. `round` goes to the nearest whole number, and a half goes away from zero: `2.5.round()` is `3.0` and `(-2.5).round()` is `-3.0`.
- `pow`, `exp`, `ln`, `sin`, `cos`, `tan` and `atan2` give the same digits on every machine, in the interpreter and in compiled programs. The angles are in radians. `y.atan2(x)` is the angle of the point `(x, y)`. The last digit can be off by one: `1.0.exp()` prints `2.7182818284590455`.
- `to_int` drops the fraction, and panics on NaN and on numbers that don't fit.
- `to_fixed(digits)` gives the number as text with exactly that many digits behind the point, rounded to the nearest one: `3.14159.to_fixed(2)` is `"3.14"`. It panics unless `digits` is from 0 to 100.
- `index_of` on a `String` gives the position of the first place where the other text starts, counted in characters. An empty text is found at 0.
- `split(separator)` cuts the text at each separator, from left to right: `"a,b,,c".split(",")` is `["a", "b", "", "c"]`. A text without the separator gives one piece, also the empty text. An empty separator gives the characters, like `chars`.
- `lines` cuts the text at each newline. A carriage return right before a newline goes away with it. A newline at the very end starts no new line, so `"a\nb\n".lines()` is `["a", "b"]`, and the empty text has no lines.
- `trim` takes away the white space at both ends, as Unicode defines it.
- `replace(old, new)` replaces every `old`, from left to right. If `old` is empty, nothing changes.
- `repeat(count)` gives the text that many times in a row. A count of 0 or less gives the empty text. It panics if the result would be longer than 2147483647 bytes.
- `to_upper` and `to_lower` change each character with the tables of Unicode, so they know more than English: `"żółw".to_upper()` is `"ŻÓŁW"`. One character can become several: `"ß".to_upper()` is `"SS"`.
- `index_of` on an array gives the position of the first item that is equal to the given one.
- `sorted` works on `Int`, `Float` and `String`, and keeps equal items in order. NaN sorts last. Text is sorted by the numbers of its characters, so `"B"` comes before `"a"`.
- `sorted_by` takes a function that says whether its first item has to come before its second: `people.sorted_by(fn(a, b) { a.age < b.age })`. It keeps the order of items if neither comes first. Both sort by merging: runs of 1, 2, 4 and more items are merged into runs of twice the length, and the function is asked about the next item of the right run and the next item of the left one. So the questions and their order are the same wherever the program runs.
- `join` works on an `Array<String>`.
- Every value that can be printed has `to_string`, also structs, enums and arrays.

**Your own `to_string`.** A program can say how its own structs and enums look as text:

```nawia
struct Money { cents: Int }

fn to_string(money: Money) -> String {
  "{money.cents / 100}.{money.cents % 100 / 10}{money.cents % 10} zł"
}

fn pay(price: Money) {
  print(price)              // 12.50 zł
  print("pay {price} now")  // pay 12.50 zł now
  print([price])            // [12.50 zł]
}
```

- It replaces the default everywhere: in `print`, in interpolation, in `price.to_string()`, and where the value is inside of another one, such as an array, an `Option` or a struct without its own `to_string`. There its text has no quotes.
- It takes one value and returns a `String`. This is the only name that several functions can have, one for each type. Two for the same type are an error.
- The built-in types (`Int`, `Float`, `Bool`, `String`, arrays, `Option`, `Result`, `Map`) keep theirs. Declaring one for them is an error.
- A type with its own `to_string` can be printed even if it contains a function.
- If it prints the same value again, as in `"{money}"`, it calls itself without an end, and the program stops with a panic (§9).

## 9. Panics and exit codes

A panic is for bugs, not for expected problems: `Int` overflow, dividing an `Int` by zero, an index outside an array, a `slice` or `insert` that doesn't fit, reading a key that a map doesn't have, calls nested too deeply, `panic(...)`, a failed `expect`. It can't be caught. It stops the program and prints a message to standard error.

The message looks like a compile error and is just as exact: it shows the source line and underlines the expression that failed, not only its line. This holds in every way of running a program. For `panic(message)` and `expect(message)`, the first line of the message is the title. Its other lines are shown below the code, as the program wrote them.

```
panic: this addition is too big for an Int

  bank.nwa:12:15

  12 |   let total = balance + deposit
     |               ^^^^^^^^^^^^^^^^^ 9223372036854775807 + 1

  An Int holds whole numbers up to 9223372036854775807.
```

| How the program ends | Exit code |
|---|---|
| `main` returns `()` or `Ok` | 0 |
| `main` returns `Err(e)`; prints `error: {e}` to standard error | 1 |
| the program has compile errors | 2 |
| panic | 101 |

How deep calls can nest depends on the machine, and is the only behaviour that may differ between ways of running a program.

A compiled program doesn't count its calls. The WebAssembly engine notices when its stack is full, and whoever runs the module turns that into the panic. `nawia run --wasm` and the playground do: the message is the same as that of `nawia run`, with exit code 101. The engine can only say which function was running and not which call it was, so the message points at the name of that function:

```
panic: calls are nested too deeply

  deep.nwa:1:4

  1 | fn down(n: Int) -> Int {
    |    ^^^^ the program was in this function

  Most often this means that a function calls itself again and again. It needs
  a case where it stops.
```

A module from `nawia build` that runs in another engine, as with `wasmtime program.wasm`, ends with the message and the exit code of that engine.

## 10. Grammar

`x*` is zero or more, `x?` optional, and `list(x)` is `(x ("," x)* ","?)?`. The newline rules of §2 apply on top: `end` is a newline that ends a statement, or the point before a closing `}`.

```ebnf
program     = item* ;
item        = function | struct | enum | constant ;
function    = "fn" lower "(" list(param) ")" ("->" type)? block ;
param       = lower ":" type ;
struct      = "struct" Upper "{" field ("," field)* ","? "}" ;
field       = lower ":" type ;
enum        = "enum" Upper "{" variant ("," variant)* ","? "}" ;
variant     = Upper ("(" type ("," type)* ","? ")")? ;
constant    = "let" lower (":" type)? "=" expr end ;

type        = Upper ("<" type ("," type)* ">")?
            | "fn" "(" list(type) ")" ("->" type)? ;

block       = "{" statement* expr? "}" ;
statement   = ("let" | "var") (lower | "_") (":" type)? "=" expr end
            | place assign_op expr end
            | "while" expr block end
            | "for" for_names "in" (expr | range) block end
            | expr end ;
for_names   = name | "(" name "," name ","? ")" ;
name        = lower | "_" ;
assign_op   = "=" | "+=" | "-=" | "*=" | "/=" | "%=" ;
place       = lower ("." lower | "[" expr "]")* ;
range       = expr (".." | "..=") expr ;

expr        = or ;
or          = and ("||" and)* ;
and         = compare ("&&" compare)* ;
compare     = sum (("==" | "!=" | "<" | "<=" | ">" | ">=") sum)? ;
sum         = product (("+" | "-") product)* ;
product     = prefix (("*" | "/" | "%") prefix)* ;
prefix      = ("-" | "!") prefix | postfix ;
postfix     = primary ( "(" list(expr) ")" | "[" expr "]" | "." lower | "?" )* ;
primary     = number | string | "true" | "false" | "(" ")" | "(" expr ")"
            | lower
            | (Upper ".")? Upper
            | Upper "{" lower ":" expr ("," lower ":" expr)* ","? "}"
            | "[" list(expr) "]"
            | "[" ":" "]" | "[" entry ("," entry)* ","? "]"
            | block
            | "if" expr block ("else" (block | if_expr))?
            | "match" expr "{" arm* "}"
            | "fn" "(" list(lower (":" type)?) ")" ("->" type)? block
            | "return" expr? | "break" | "continue" ;
entry       = expr ":" expr ;
if_expr     = "if" expr block ("else" (block | if_expr))? ;

arm         = pattern ("if" expr)? "=>" expr ("," | end) ;
pattern     = single ("|" single)* ;
single      = "_" | lower | "true" | "false" | string_no_interpolation
            | int | int (".." | "..=") int
            | (Upper ".")? Upper ("(" pattern ("," pattern)* ","? ")")?
            | Upper "{" (lower (":" pattern)? ",")* (lower (":" pattern)? | "..")? "}" ;
int         = "-"? number ;
```

`return`, `break` and `continue` are expressions so that they fit in a `match` arm. They have no value, and are accepted where any type is expected.

`-9223372036854775808` is read as one literal, so the smallest `Int` can be written down.

## 11. Not in version 1

User defined generics, modules and imports, sets, map keys of other types, tuples, reading input, files, concurrency, operator overloading, bitwise operators, multi-line strings. Some will come later. The syntax leaves room for all of them.
