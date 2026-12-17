//! Closures, and the variables that they share.

use nawia_interp::Ending;

use crate::{output, run_source};

#[test]
fn closures_share_variables() {
    let source = "
fn counter() -> fn() -> Int {
  var count = 0
  fn() {
    count += 1
    count
  }
}

fn main() {
  let a = counter()
  let b = counter()
  print([a(), a(), b(), a()])

  var total = 0
  let add = fn(n: Int) { total += n }
  add(5)
  total *= 10
  add(1)
  print(total)
}
";
    assert_eq!(output(source), "[1, 2, 1, 3]\n51\n");
}

/// A closure in a closure, and arrays that they change together.
#[test]
fn nested_closures() {
    let source = body!(
        "  var rows = [[0], [0]]
  let before = rows
  let change = fn(row: Int) {
    fn(value: Int) {
      let old = rows[row][0]
      rows[row][0] = value
      old
    }
  }
  let first = change(0)
  print(first(1) + first(2))
  print(change(1)(3))
  rows[1][0] += 10
  print(rows)
  print(before)"
    );
    assert_eq!(output(source), "1\n0\n[[2], [13]]\n[[0], [0]]\n");
}

/// Each round of a loop has variables of its own.
#[test]
fn rounds_do_not_share() {
    let source = "
fn none() -> Int { 0 }

fn main() {
  var all = [none, none, none]
  for i in 0..3 {
    var own = i * 10
    all[i] = fn() {
      own += i
      own
    }
  }
  print([all[0](), all[1](), all[2](), all[2]()])
}
";
    assert_eq!(output(source), "[0, 11, 22, 24]\n");
}

#[test]
fn parameters_and_pattern_names_can_be_captured() {
    let source = "
fn adder(n: Int) -> fn(Int) -> Int { fn(x) { x + n } }

fn main() {
  print(adder(2)(3))
  let get = match Some(7) {
    Some(n) => fn() { n },
    None => fn() { 0 },
  }
  print(get())
}
";
    assert_eq!(output(source), "5\n7\n");
}

#[test]
fn every_kind_of_function_is_a_value() {
    let source = "
struct Button { label: String, press: fn(String) }
enum Shape { Circle(Int), Rect(Int, Int) }

fn twice(f: fn(Int) -> Int, n: Int) -> Int { f(f(n)) }
fn triple(n: Int) -> Int { n * 3 }

fn main() {
  print(twice(triple, 2))
  let rect = Rect
  print(rect(1, 2))
  let some: fn(Int) -> Option<Int> = Some
  print(some(3))
  let biggest: fn(Int, Int) -> Int = max
  print(biggest(4, 5))
  let button = Button { label: \"ok\", press: print }
  button.press(button.label)
}
";
    assert_eq!(output(source), "18\nRect(1, 2)\nSome(3)\n5\nok\n");
}

#[test]
fn return_and_question_mark_leave_only_the_closure() {
    let source = "
fn main() {
  let check = fn(n: Int) {
    if n < 0 { return \"below\" }
    \"fine\"
  }
  print(check(-1) + \" \" + check(1))
  let next = fn(n: Option<Int>) -> Option<Int> { Some(n? + 1) }
  print([next(Some(1)), next(None)])
}
";
    assert_eq!(output(source), "below fine\n[Some(2), None]\n");
}

/// The only way to a closure that calls itself: a `var` that holds it.
#[test]
fn a_closure_that_calls_itself() {
    let source = body!(
        "  var factorial = fn(n: Int) { n }
  factorial = fn(n: Int) { if n < 2 { 1 } else { n * factorial(n - 1) } }
  print(factorial(10))"
    );
    assert_eq!(output(source), "3628800\n");
}

/// Freeing a very long chain must not use up the stack, but calling it does,
/// which is a clean panic.
#[test]
fn a_long_chain_of_closures() {
    let code = |end: &str| {
        format!(
            "fn main() {{
  var f = fn(n: Int) {{ n }}
  for _ in 0..200000 {{
    let inner = f
    f = fn(n: Int) {{ inner(n) + 1 }}
  }}
  {end}
}}
"
        )
    };
    assert_eq!(output(&code("f = fn(n: Int) { n }\n  print(f(1))")), "1\n");
    let ran = run_source(&code("print(f(1))"));
    assert!(matches!(ran.ending, Ending::Panic(_)));
}
