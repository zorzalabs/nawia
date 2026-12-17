//! Functions, blocks and loops, and the order in which things happen.

use crate::engine::output;

#[test]
fn functions() {
    let source = "
fn gcd(a: Int, b: Int) -> Int {
  if b == 0 { a } else { gcd(b, a % b) }
}

fn is_even(n: Int) -> Bool { if n == 0 { true } else { is_odd(n - 1) } }
fn is_odd(n: Int) -> Bool { if n == 0 { false } else { is_even(n - 1) } }

fn mixed(a: Int, nothing: Unit, b: Float, c: Bool) -> Float {
  print(nothing)
  if c { a.to_float() + b } else { b }
}

fn twice(n: Int) -> Int { return n * 2 }

fn nothing() { }

fn main() {
  print(gcd(1071, 462))
  print(is_even(1001))
  print(3.twice().twice())
  print(mixed(1, nothing(), 0.5, true))
  print(nothing() == ())
}
";
    assert_eq!(output(source), "21\nfalse\n12\n()\n1.5\ntrue\n");
}

#[test]
fn blocks() {
    let source = body!(
        "  let a = 1
  let b = {
    let a = 10
    a + 1
  }
  print(a + b)
  print(if a > b { 1.5 } else if a == b { 2.5 } else { 3.5 })
  print({ })
  print(if a == 1 { })
  let _ = a + b
  var c = 5
  c += { c = 100
    1 }
  print(c)
  c -= 1
  c *= 7
  c /= 2
  c %= 8
  print(c)
  var f = 1.0
  f /= 3.0
  f %= 0.25
  print(f)
  var u = ()
  u = print(u)"
    );
    assert_eq!(
        output(source),
        "12\n3.5\n()\n()\n6\n1\n0.08333333333333331\n()\n"
    );
}

#[test]
fn loops() {
    let source = body!(
        "  for i in 0..3 { print(i) }
  for i in 2..=3 { print(i) }
  for i in 3..0 { print(i) }
  for i in 3..=2 { print(i) }
  for _ in 0..2 { print(true) }
  for i in 9223372036854775806..=9223372036854775807 { print(i) }
  for i in 9223372036854775806..9223372036854775807 { print(i) }
  for i in 0..=10 {
    if i == 1 { continue }
    if i == 3 { break }
    for j in 0..10 {
      if j == 1 { break }
      print(i * 10 + j)
    }
  }
  var n = 0
  while n < 10 {
    n += 1
    if n % 2 == 0 { continue }
    if n > 7 { break }
    print(n)
  }
  while true {
    n += 1
    if n > 20 { break }
  }
  print(n)"
    );
    let wanted = "0\n1\n2\n2\n3\ntrue\ntrue\n9223372036854775806\n9223372036854775807\n\
                  9223372036854775806\n0\n20\n1\n3\n5\n7\n21\n";
    assert_eq!(output(source), wanted);
}

/// The end of a range is worked out once, and the body can't change it.
#[test]
fn ranges_are_worked_out_once() {
    let source = "
fn say(n: Int) -> Int {
  print(n)
  n
}

fn main() {
  var end = 3
  for i in say(1)..say(end) {
    end = 10
    print(i * 100)
  }
}
";
    assert_eq!(output(source), "1\n3\n100\n200\n");
}

#[test]
fn from_left_to_right() {
    let source = "
fn number(n: Int) -> Int {
  print(n)
  n
}

fn yes(n: Int) -> Bool {
  print(n)
  true
}

fn add(a: Int, b: Int, c: Int) -> Int { a + b + c }

fn main() {
  print(add(number(1), number(2) * number(3), number(4)))
  print(yes(5) || yes(6))
  print(!yes(7) && yes(8))
  print(min(number(9), number(10)) - number(11) / number(12))
}
";
    assert_eq!(
        output(source),
        "1\n2\n3\n4\n11\n5\ntrue\n7\nfalse\n9\n10\n11\n12\n9\n"
    );
}

#[test]
fn constants() {
    let source = "
let cells = width * 20
let width = 40
let half = 1.0 / 2.0
let is_big = cells > 100 && half < 1.0
let nothing = ()

fn main() {
  print(cells)
  print(half)
  print(is_big)
  print(nothing)
  print(pi)
}
";
    assert_eq!(output(source), "800\n0.5\ntrue\n()\n3.141592653589793\n");
}

/// Code that leaves in the middle of something.
#[test]
fn leaving_early() {
    let source = "
fn first_square_above(limit: Int) -> Int {
  for n in 0..1000 {
    let square = { if n * n > limit { return n * n }
      0 }
    while square == 1 { }
  }
  -1
}

fn forever(limit: Int) -> Int {
  var n = 1
  while true {
    if n > limit { return n }
    n *= 2
  }
}

fn in_an_argument(n: Int) -> Int {
  print(n + (if n > 0 { 1 } else { return -5 }))
  let both = if n > 10 { return 1 } else { return 2 }
  both
}

fn in_conditions(n: Int) -> Bool {
  while { if n == 0 { return true }
    false } { }
  for _ in n..(if n == 1 { return false } else { 2 }) { print(n) }
  n == 2 || return false
}

fn text(n: Int) -> Int {
  let a = -{ if n == 3 { return 0 }
    n }
  var i = 0
  while i < 5 {
    i += if i == 2 { break } else { 1 }
  }
  a + i
}

fn main() {
  print(first_square_above(50))
  print(forever(1000))
  print(in_an_argument(0))
  print(in_an_argument(5))
  print(in_an_argument(50))
  for n in 0..4 { print(in_conditions(n)) }
  for n in 2..4 { print(text(n)) }
  let x = return
  print(x)
}
";
    output(source);
}

#[test]
fn programs_from_the_specification() {
    let source = "
fn collatz(start: Int) -> Int {
  var n = start
  var steps = 0
  while n != 1 {
    n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 }
    steps += 1
  }
  steps
}

fn main() { print(collatz(27)) }
";
    assert_eq!(output(source), "111\n");
}
