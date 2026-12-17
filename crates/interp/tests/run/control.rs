//! Functions, blocks, loops, and the order in which things happen.

use crate::{gives, output};

#[test]
fn functions_call_each_other() {
    let source = "
fn gcd(a: Int, b: Int) -> Int {
  if b == 0 { a } else { gcd(b, a % b) }
}

fn is_even(n: Int) -> Bool { if n == 0 { true } else { is_odd(n - 1) } }
fn is_odd(n: Int) -> Bool { if n == 0 { false } else { is_even(n - 1) } }

fn main() {
  print(gcd(1071, 462))
  print(is_even(1001))
  print(3.twice().twice())
}

fn twice(n: Int) -> Int { return n * 2 }
";
    assert_eq!(output(source), "21\nfalse\n12\n");
}

#[test]
fn blocks_have_values_and_scopes() {
    let source = body!(
        "  let a = 1
  let b = {
    let a = 10
    a + 1
  }
  print(a + b)
  print(if a > b { \"more\" } else if a == b { \"same\" } else { \"less\" })
  print({ })"
    );
    assert_eq!(output(source), "12\nless\n()\n");
}

#[test]
fn ranges() {
    let source = body!(
        "  for i in 0..3 { print(i) }
  for i in 2..=3 { print(i) }
  for i in 3..0 { print(i) }
  for _ in 0..2 { print(\"again\") }
  for i in 9223372036854775806..=9223372036854775807 { print(i) }
  for i in 0..10 {
    if i == 1 { continue }
    if i == 3 { break }
    for j in 0..10 {
      if j == 1 { break }
      print(\"{i} {j}\")
    }
  }"
    );
    let wanted = "0\n1\n2\n2\n3\nagain\nagain\n9223372036854775806\n9223372036854775807\n\
                  0 0\n2 0\n";
    assert_eq!(output(source), wanted);
}

#[test]
fn return_leaves_loops_and_blocks() {
    let source = "
fn first_square_above(limit: Int) -> Int {
  for n in 0..1000 {
    let square = { if n * n > limit { return n * n }
      0 }
    while square == 1 { }
  }
  -1
}

fn main() { print(first_square_above(50)) }
";
    assert_eq!(output(source), "64\n");
}

/// Every call says when it happens.
#[test]
fn from_left_to_right() {
    let source = "
fn number(n: Int) -> Int {
  print(n)
  n
}

fn yes(text: String) -> Bool {
  print(text)
  true
}

fn add(a: Int, b: Int, c: Int) -> Int { a + b + c }

fn main() {
  print(add(number(1), number(2) * number(3), number(4)))
  print(yes(\"a\") || yes(\"b\"))
  print(!yes(\"c\") && yes(\"d\"))
  print(\"{number(5)} {number(6)}\")
}
";
    assert_eq!(
        output(source),
        "1\n2\n3\n4\n11\na\ntrue\nc\nfalse\n5\n6\n5 6\n"
    );
}

#[test]
fn constants() {
    let source = "
let cells = width * 20
let width = 40
let name = \"grid\" + \"!\"

fn main() {
  print(\"{name} {cells}\")
}
";
    assert_eq!(output(source), "grid! 800\n");
}

#[test]
fn what_never_gives_a_value() {
    gives(&[("if true { 1 } else { return }", "1")]);
    assert_eq!(output(body!("  let x = return\n  print(x)")), "");
}
