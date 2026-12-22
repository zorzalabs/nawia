//! Messages about methods, calls with a dot, and built-in functions.

use crate::codes;

const PLOT: &str = "struct Plot { area: Float, scale: fn(Float) -> Float }\n";

snapshots! {
    unknown: [
        body!("  let scores = [12, 7, 30]\n  let n = scores.lenght()"),
        body!("  let n = [1].size()"),
        "fn first_word(s: Option<String>) -> Int { s.length() }\n",
        "fn double(n: Int) -> Int { n * 2 }\nfn f() -> Int { 2.5.double() + 2.duoble() }\n",
        "fn f(double: fn(Int) -> Int) -> Int { 2.double() }\n",
        "fn f(b: Bool) -> Int { b.abs() }\n",
    ];
    text_to_number: [
        body!("  let n = \"12\".to_int()"),
        body!("  let x = \"1.5\".to_float()"),
        body!("  let n = 12.to_int()"),
    ];
    without_parentheses: [
        "fn f(xs: Array<Int>) -> Int { xs.length }\n",
    ];
    as_function: [
        "fn f(xs: Array<Int>) -> Int { length(xs) }\n",
        "fn f(s: String) -> String { repeat(s + s, 2) }\n",
    ];
    arguments: [
        body!("  var xs = [1]\n  xs.push(\"a\")"),
        body!("  var xs = []\n  xs.push(1)\n  xs.push(\"a\")"),
        body!("  let xs = \"a b\".split()"),
        body!("  let x = \"abc\".slice(1)"),
        body!("  let x = [1].first().unwrap_or(\"a\")"),
        body!("  let x = min(1, 2.0)"),
        body!("  print(1, 2)"),
        body!("  panic(3)"),
    ];
    changes: [
        body!("  let xs = [1]\n  xs.push(2)"),
        body!("  [1].push(2)"),
        "fn f(xs: Array<Array<Int>>) { xs[0].clear() }\n",
    ];
    field_holds_no_function: [
        &[PLOT, "fn area(plot: Plot, scale: Float) -> Float { plot.area * scale }\n\
                 fn f(plot: Plot) {\n  print(plot.area(2.0))\n}\n"].concat(),
        &[PLOT, "fn f(plot: Plot) {\n  print(plot.area())\n}\n"].concat(),
        &[PLOT, "fn f(plot: Plot) {\n  print(plot.area(1))\n}\n"].concat(),
    ];
    field_takes_other_values: [
        &[PLOT, "fn scale(plot: Plot, by: Int) -> Int { by }\n\
                 fn f(plot: Plot) {\n  print(plot.scale(2))\n}\n"].concat(),
        &[PLOT, "fn scale(plot: Plot, by: String) -> Int { 1 }\n\
                 fn f(plot: Plot) {\n  print(plot.scale(2))\n}\n"].concat(),
    ];
    hidden: [
        "fn length(xs: Array<Int>) -> Int { 0 }\n",
        "fn to_string(n: Int) -> String { \"\" }\n",
    ];
    printing: [
        body!("  print(main)"),
        body!("  print(\"it is {[main]}\")"),
        body!("  let x = [main].to_string()"),
        body!("  [main].each(print)"),
    ];
    wrong_items: [
        body!("  let x = [1, 2].join(\", \")"),
        body!("  let x = [true].sorted()"),
        body!("  let x = max(\"a\", \"b\")"),
        body!("  let x = [main].contains(main)"),
    ];
}

/// The specification shows one of these messages in full.
#[test]
fn the_example_in_the_specification() {
    let source = "struct Plot { area: Float }

fn area(plot: Plot, scale: Float) -> Float {
  plot.area * scale
}

fn main() {
  let plot = Plot { area: 1.0 }
  print(plot.area(2.0))
}
";
    let spec = include_str!("../../../../docs/SPEC.md");
    let start = spec.find("error[E0312]").expect("the example");
    let example = spec[start..].split("```").next().expect("the end");
    assert_eq!(
        crate::show(&[source]).replace("test.nwa", "shapes.nwa"),
        example
    );
}

#[test]
fn a_field_wins_if_both_work() {
    let source = "struct Counter { next: fn(Int) -> String }
fn next(c: Counter, n: Int) -> Int { n }
fn f(c: Counter) -> String { c.next(1) }
fn g(c: Counter) -> String { (c.next)(1) }
fn h(c: Counter) -> Int { next(c, 1) }
";
    assert_eq!(codes(source), [""; 0]);
}

#[test]
fn correct_calls() {
    let source = "struct Point { x: Float, y: Float }
fn length(p: Point) -> Float { (p.x * p.x + p.y * p.y).sqrt() }
fn min(a: String, b: String) -> String { if a < b { a } else { b } }
fn f(p: Point) -> Float {
  var words = []
  words.push(\"a\")
  var grid = [[1, 2], [3]]
  grid[0].push(words.length())
  let last = grid[1].pop().ok_or(\"empty\").ok().expect(\"one\")
  print(\"{p} {words.join(\", \")} {last} {min(\"a\", \"b\")}\")
  words.each(print)
  \"hello\".print()
  p.length().max(pi).pow(2.0)
}
";
    assert_eq!(codes(source), [""; 0]);
}

#[test]
fn calls_in_calls_are_fast() {
    let depth = 45;
    let source = format!(
        "{PLOT}fn area(p: Plot, f: Float) -> Float {{ f }}\nfn f(p: Plot) -> Float {{ {}1{} }}\n",
        "p.area(".repeat(depth),
        ")".repeat(depth)
    );
    let found = codes(&source);
    assert!(found.len() <= depth + 1, "{found:?}");
}
