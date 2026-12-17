//! Messages about values, variables and code that nobody uses.

use nawia_syntax::parse;
use nawia_types::{Options, check};

use crate::{all_codes, codes};

const FUNCTIONS: &str = "fn save() -> Result<Int, String> { Ok(1) }\n\
                         fn find() -> Option<Int> { None }\n\
                         fn count() -> Int { 1 }\n";

fn with(code: &str) -> String {
    format!("{FUNCTIONS}{code}\n")
}

snapshots! {
    unused_results: [
        &with("fn main() {\n  save()\n  find()\n}"),
        &with("fn f() -> Result<Bool, String> {\n  save()\n  Ok(true)\n}"),
        &with("fn f(stack: Array<Int>) {\n  var s = stack\n  s.pop()\n}"),
        &with("fn f(n: Int) {\n  match n {\n    0 => save(),\n    _ => print(n),\n  }\n}"),
    ];
    unused_variables: [
        "fn f(a: Int) {\n  let b = 1\n  for i in 0..3 { print(\"hi\") }\n}\n",
        "struct P { x: Int, y: Int }\nfn f(p: P) -> Int {\n  match p { P { x, y } => x }\n}\n",
        "enum E { A(Int), B(Int) }\nfn f(e: E) -> Int {\n  match e { A(n) | B(n) => 1 }\n}\n",
        "fn f() {\n  var total = 0\n  for i in 0..3 { total += i }\n}\n",
    ];
    never_changes: ["fn f() {\n  var x = 1\n  print(x)\n}\n"];
    unreachable: [
        "fn f() -> Int {\n  return 1\n  print(2)\n  3\n}\n",
        "fn f(n: Int) -> Int {\n  if n > 1 {\n    return 1\n  } else {\n    panic(\"no\")\n  }\n  3\n}\n",
        "fn f() {\n  while true {\n    break\n    print(1)\n  }\n}\n",
        "fn f() {\n  while true {\n    print(1)\n  }\n  print(2)\n}\n",
        "fn f() -> Int {\n  while true {\n    while true { break }\n  }\n  2\n}\n",
    ];
    unused_values: [
        &with("fn f() {\n  count()\n  print(1)\n}"),
        &with("fn f() {\n  count()\n}"),
        &with("fn f(n: Int) {\n  if n > 1 { n + 1 } else { 2 }\n}"),
        &with("fn fact(n: Int) -> Int {\n  if n < 2 { 1 }\n  n * fact(n - 1)\n}"),
        &with("fn main() {\n  var x = 1\n  x == 2\n  print(x)\n}"),
        &with("fn f(xs: Array<Int>) {\n  xs.map(fn(x) { print(x) })\n  xs.sorted()\n  print(xs)\n}"),
        &with("fn f() {\n  count\n  print(1)\n}"),
        &with("fn f(a: Int, b: Int) -> Int {\n  let c = a\n    - b\n  c\n}"),
        &with("fn f(a: Int, b: Int) -> Int {\n  a\n  - b\n}"),
    ];
}

#[test]
fn nothing_is_unused() {
    let source = with(
        "fn f(n: Int) {
  let _ = save()
  var xs = [n]
  if n > 1 { xs.push(1) } else { panic(\"no\") }
  match n {
    0 => xs.push(2),
    1 => return,
    _ => { print(xs) }
  }
  xs.each(fn(x) { print(x) })
}",
    );
    assert_eq!(all_codes(&source), [""; 0]);
}

#[test]
fn variables_are_used() {
    let source = "struct P { x: Int }
fn f(_n: Int) -> P {
  var p = P { x: 1 }
  p.x = 2
  var count = 0
  let add = fn() { count += 1 }
  add()
  for _ in 0..3 { print(count) }
  [1].each(fn(_x) { print(1) })
  p
}
";
    assert_eq!(all_codes(source), [""; 0]);
}

#[test]
fn warnings_wait_for_errors() {
    assert_eq!(
        all_codes("fn f(a: Int) {\n  1 + 1\n  print(b)\n}\n"),
        ["E0201"]
    );
}

#[test]
fn unused_values_can_be_allowed() {
    let source = with("fn f() {\n  save()\n  1 + 1\n  find()\n}");
    assert_eq!(codes(&source), ["E0310", "E0310"]);
    let options = Options {
        unused_values: false,
        needs_main: false,
    };
    assert_eq!(check(&source, &parse(&source), options).diagnostics, []);
}
