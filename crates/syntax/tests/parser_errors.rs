//! Snapshots of every parser error, the way a reader sees it.

use nawia_diagnostics::{Color, SourceFile, render};
use nawia_syntax::{PARSER_CODES, parse};

/// Renders everything that is wrong with each source.
fn show(sources: &[&str]) -> String {
    let mut out = String::new();
    for source in sources {
        let file = SourceFile::new("test.nwa", *source);
        let diagnostics = parse(source).diagnostics;
        assert!(!diagnostics.is_empty(), "no error in {source:?}");
        for diagnostic in diagnostics {
            if !out.is_empty() {
                out.push_str("\n----------\n\n");
            }
            out.push_str(&render(&file, &diagnostic, Color::Off));
        }
    }
    out
}

macro_rules! snapshots {
    ($($name:ident: $sources:expr;)*) => {
        $(
            #[test]
            fn $name() {
                insta::assert_snapshot!(show(&$sources));
            }
        )*

        /// No code may be left without a snapshot.
        #[test]
        fn every_code_has_a_snapshot() {
            let all = [$(show(&$sources)),*].concat();
            for code in PARSER_CODES {
                assert!(all.contains(&format!("[{code}]")), "{code} has no snapshot");
            }
        }
    };
}

/// Puts statements into a function.
macro_rules! body {
    ($code:literal) => {
        concat!("fn main() {\n", $code, "\n}\n")
    };
}

snapshots! {
    five_mistakes: [FIVE_MISTAKES];
    unexpected: [
        body!("  let x ="),
        body!("  let x = 1 +\n  let y = 2"),
        body!("  let x = f(1, , 2)"),
        body!("  let x = [, 1]"),
        body!("  x: Int = 5"),
        body!("  let in = 5"),
        body!("  for x xs { }"),
        body!("  match x { 1 -> a, 2: b }"),
        body!("  draw(width: 3, height: 4)"),
        body!("  print(\"{price:.2}\")"),
        body!("  let f = fn x { x }"),
        body!("  else { a() }"),
        "fn main { }\n",
        "fn one() Int { 1 }\n",
    ];
    two_statements: [
        body!("  let a = 1 let b = 2"),
        body!("  print \"hello\""),
        body!("  a() b()"),
    ];
    unclosed: [
        "fn main() {\n  if a {\n    b()\n  c()\n}\n",
        "fn main() {\n  print(max(1, 2)\n  print(3)\n}\n",
        "fn main() {\n  let xs = [1, 2\n  print(xs)\n}\n",
        "fn main() {\n  f([1, 2\n}\n",
    ];
    extra_closer: [
        body!("  print(1))"),
        "fn main() {\n}\n}\n",
        body!("  print([1, 2)]"),
        body!("  f(a]"),
    ];
    missing_braces: [
        body!("  if x > 3 print(x)"),
        body!("  while x > 3:\n    x -= 1\n    print(x)\n  print(0)"),
        body!("  if x > 3\n    print(x)\n  }"),
        "fn main()\n",
    ];
    missing_comma: [
        body!("  f(1 2)"),
        body!("  let xs = [1, 2 3]"),
        "struct Point {\n  x: Float\n  y: Float\n}\n",
    ];
    assign_in_expression: [
        body!("  if x = 5 { print(x) }"),
        body!("  f(x += 1)"),
        body!("  match x { 1 => total += 1, _ => { } }"),
    ];
    chained_comparison: [
        body!("  if 0 < x < 10 { }"),
        body!("  let ok = a == b == c == d"),
    ];
    word_operators: [
        body!("  if a and b or c { }"),
        body!("  if not a { }"),
        body!("  if not a == b { }"),
    ];
    null: [
        body!("  let x = null"),
        body!("  let x = nil\n  let y = nil"),
    ];
    foreign_words: [
        "const SIZE = 3\n",
        "function main() { }\n",
        "def main():\n  print(1)\n",
        "pub fn main() { }\n",
        "class Point { x: Float }\n",
        "import math\n",
        body!("  let mut x = 1"),
        body!("  if a { } elif b { }"),
        body!("  if a === b { }"),
        body!("  let x = 2 ** 8"),
        body!("  let x = a ?? b"),
        body!("  switch (x) {\n    1 => a(),\n    _ => b(),\n  }"),
        body!("  try {\n    save(text)\n  } catch (error) {\n    print(error)\n  }"),
        body!("  let p = new Point(1, 2)"),
        body!("  let q = new Point { x: 1, y: 2 }"),
        body!("  print(f\"hello {name}\")"),
    ];
    increment: [
        body!("  i++"),
        body!("  i--"),
        body!("  f(i++)"),
    ];
    missing_type: [
        "fn add(a, b) -> Int { a + b }\n",
        "fn twice(a) -> Int { a + a }\n",
        "fn twice(Int a) -> Int { a + a }\n",
        "struct Point { x, y: Float }\n",
    ];
    capital_letters: [
        "struct point { x: Float }\n",
        "fn Area() { }\n",
        "enum Color { red, Green }\n",
        "fn f(a: string) { }\n",
        "fn f(a: i32) { }\n",
    ];
    foreign_closures: [
        body!("  let f = x => x + 1"),
        body!("  let f = (a, b) => a + b"),
        body!("  let f = |x| x + 1"),
        body!("  let f = fn(x) => x + 1"),
    ];
    range_as_value: [
        body!("  let xs = 0..10"),
    ];
    empty_interpolation: [
        body!("  print(\"{}\")"),
    ];
    bad_target: [
        body!("  f() = 1"),
        body!("  a + b = 1"),
        body!("  _ = f()"),
    ];
    misplaced: [
        "print(1)\n",
        "var total = 0\n",
        body!("  fn helper() { }"),
        "struct Shape {\n  size: Int,\n  fn area() { }\n}\n",
        body!("  let x = for y in z { }"),
        body!("  let x = while true { }"),
    ];
    ternary: [
        body!("  let x = a ? b : c"),
    ];
    too_deep: [
        &format!("fn main() {{\n{}1{}\n}}\n", "(\n".repeat(300), ")\n".repeat(300)),
    ];
    foreign_types: [
        "fn f(a: Int[]) { }\n",
        "fn f(a: [Int]) { }\n",
        "fn f(a: Int?) { }\n",
        "fn f() -> () { }\n",
        "fn first<T>(a: Array<T>) { }\n",
    ];
    bad_patterns: [
        body!("  match x { 1.5..2.5 => a, _ => b }"),
        body!("  match x { (a) => a }"),
        body!("  match x { a + 1 => a }"),
        body!("  match shape { Circle(..) => 1, Square(side, ..) => 2 }"),
    ];
    struct_literals: [
        body!("  let p = Point { x, y: 1.0 }"),
        body!("  let p = Point { }"),
        body!("  let p = Point { x: 1.0, ..q }"),
    ];
    empty_declarations: [
        "struct Empty { }\n",
        "enum Never { }\n",
        "enum Shape { Dot() }\n",
    ];
    foreign_for: [
        body!("  for (let i = 0; i < 10; i++) {\n    print(i)\n  }"),
        body!("  for (name in names) { }"),
        body!("  for key, value in ages.entries() { }"),
        body!("  for (a, b, c) in xs { }"),
    ];
    misspelled_keywords: [
        "fnn main() { }\n",
        "strcut Point { x: Float }\n",
        "enmu Color { Red, Green }\n",
        body!("  lte x = 1\n  vra y = 2"),
        body!("  whle x > 0 { x -= 1 }"),
        body!("  fro name in names { print(name) }"),
        body!("  for name on names { print(name) }"),
        body!("  if x > 0 { a() } esle { b() }"),
        body!("  let y = mtach x { 0 => a, _ => b }"),
        body!("  retrun x + 1"),
    ];
    tuples: [
        body!("  let p = (1, 2)"),
        "fn f() -> (Int, Int) { }\n",
    ];
}

const FIVE_MISTAKES: &str = "\
struct Point { x: Float, y: Float }

fn length(p) -> Float {
  (p.x * p.x + p.y * p.y).sqrt()
}

fn main() {
  let points = [Point { x: 3.0, y: 4.0 } Point { x: 6.0, y: 8.0 }]
  var count = 0
  for p in points {
    if length(p) > 5.0 and count = 0 {
      count++
    }
  }
  print(\"far away: {count}\")
}
";

#[test]
fn five_mistakes_give_five_errors() {
    assert_eq!(parse(FIVE_MISTAKES).diagnostics.len(), 5);
}
