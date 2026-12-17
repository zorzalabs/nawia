# Error codes

Every message of the compiler has a code, such as `E0001`. This page has an entry for each one: what it means, an example, and a way to fix it.

The codes are grouped: `E00xx` is about single words, numbers and characters, `E01xx` about the structure of the code, `E02xx` about names, `E03xx` about types, and `E04xx` about patterns. Warnings start with `W`.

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
