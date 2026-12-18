//! Functions as values, and closures with the variables that they share.

use crate::engine::{output, panic_message};

#[test]
fn every_kind_of_function_is_a_value() {
    let source = "
struct Counter { step: fn(Int) -> Int, name: String }
enum Shape { Dot, Line(Int, Int), Named(String) }

fn double(n: Int) -> Int { n * 2 }
fn apply(f: fn(Int) -> Int, x: Int) -> Int { f(x) }
fn say(f: fn(String), text: String) { f(text) }
fn nothing() {}
fn run(f: fn()) -> fn() { f() \n f }

fn main() {
  print(apply(double, 4))
  let c = Counter { step: double, name: \"twice\" }
  print(c.step(21))
  let make = Line
  print([make(1, 2), Dot, Shape.Named(\"a\")])
  let name: fn(String) -> Shape = Named
  print(name(\"b\"))
  let some: fn(Int) -> Option<Int> = Some
  let bad: fn(String) -> Result<Unit, String> = Err
  print(some(3))
  print(bad(\"no\"))
  let show = print
  show(\"text\")
  let number: fn(Int) = print
  number(4)
  let unit: fn(Unit) = print
  unit(())
  let most = max
  print(most(3, 9))
  let least: fn(Float, Float) -> Float = min
  print(least(1.5, -0.0))
  say(print, \"printed\")
  say(fn(text) { print(text + \"!\") }, \"closure\")
  run(run(nothing))()
}
";
    let wanted = "8\n42\n[Line(1, 2), Dot, Named(\"a\")]\nNamed(\"b\")\nSome(3)\nErr(\"no\")\n\
                  text\n4\n()\n9\n-0.0\nprinted\nclosure!\n";
    assert_eq!(output(source), wanted);
}

#[test]
fn closures_take_values_along() {
    let source = "
struct Point { x: Int, y: Int }

fn adder(n: Int) -> fn(Int) -> Int { fn(x) { x + n } }
fn twice(f: fn(Int) -> Int) -> fn(Int) -> Int { fn(x) { f(f(x)) } }

fn main() {
  let add5 = adder(5)
  print(add5(1))
  print(twice(add5)(0))
  print(twice(twice(adder(1)))(1))
  let get = match Some(7) {
    Some(n) => fn() { n },
    None => fn() { 0 },
  }
  print(get())
  let nothing = ()
  let text = \"kept\"
  let both = fn(a: Int) { fn(b: Float) { fn() { \"{text} {a} {b} {nothing}\" } } }
  print(both(1)(2.5)())
  let early = fn(n: Int) -> Int {
    if n > 2 { return 100 }
    n
  }
  print(early(1) + early(5))

  // A captured value is a copy: later changes don't reach it.
  var xs = [1, 2, 3]
  var p = Point { x: 1, y: 2 }
  let seen = xs
  let old = p
  let look = fn() { \"{seen} {old}\" }
  xs.push(4)
  p.x = 10
  print(look())
  print(\"{xs} {p}\")
}
";
    let wanted = "6\n10\n5\n7\nkept 1 2.5 ()\n101\n[1, 2, 3] Point { x: 1, y: 2 }\n\
                  [1, 2, 3, 4] Point { x: 10, y: 2 }\n";
    assert_eq!(output(source), wanted);
}

/// A captured `var` is shared: the closure and the code around it see each
/// other's changes.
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

fn none() -> Int { 0 }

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

  var rows = [[0], [0]]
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
  rows.push([5])
  print(rows)
  print(before)

  // Each round of a loop has variables of its own.
  var all = [none, none, none]
  for i in 0..3 {
    var own = i * 10
    all[i] = fn() {
      own += i
      own
    }
  }
  print([all[0](), all[1](), all[2](), all[2]()])

  // The only way to a closure that calls itself: a `var` that holds it.
  var factorial = fn(n: Int) { n }
  factorial = fn(n: Int) { if n < 2 { 1 } else { n * factorial(n - 1) } }
  print(factorial(10))
}
";
    let wanted = "[1, 2, 1, 3]\n51\n1\n0\n[[2], [13], [5]]\n[[0], [0]]\n[0, 11, 22, 24]\n3628800\n";
    assert_eq!(output(source), wanted);
}

/// A long chain of closures is garbage in the end, and the engine frees it.
#[test]
fn a_long_chain_of_closures() {
    let source = "
fn main() {
  var f = fn(n: Int) { n }
  for _ in 0..200000 {
    let inner = f
    f = fn(n: Int) { inner(n) + 1 }
  }
  f = fn(n: Int) { n }
  print(f(1))
}
";
    assert_eq!(output(source), "1\n");
}

/// The message shows the call, wherever the function came from.
#[test]
fn panic_as_a_value() {
    let message = panic_message(
        "fn say(f: fn(String), text: String) { f(text) }\n\n\
         fn main() {\n  say(print, \"fine\")\n  say(panic, \"no luck\\nat all\")\n}\n",
    );
    assert!(message.contains("panic: no luck\n"), "{message}");
    assert!(message.contains("test.nwa:1:39"), "{message}");
    assert!(message.contains("  at all\n"), "{message}");

    let message = panic_message(body!(
        "  let stop = panic\n  let other = fn(text: String) { print(text) }\n  \
         other(\"a\")\n  if true { stop(\"\") }\n  other(\"b\")"
    ));
    assert!(message.contains("the program gave no reason"), "{message}");
    assert!(message.contains("test.nwa:5:13"), "{message}");

    let message = panic_message(body!(
        "  let pick: fn(String) -> Int = panic\n  print(pick(\"chosen\") + 1)"
    ));
    assert!(message.contains("panic: chosen\n"), "{message}");
}

/// A closure holds a value, and the function around it gives the same value
/// back as its result. From then on two places have it.
#[test]
fn a_value_that_a_closure_holds_and_its_function_returns() {
    let source = "
fn main() {
  var stash: Array<fn() -> Array<Int>> = []
  let maker = fn() -> Array<Int> {
    let made = [1]
    stash.push(fn() { made })
    made
  }
  var mine = maker()
  mine.push(2)
  print(mine)
  print(stash[0]())
  var again = stash[0]()
  again.push(3)
  print(again)
  print(stash[0]())
}
";
    assert_eq!(output(source), "[1, 2]\n[1]\n[1, 3]\n[1]\n");
}
