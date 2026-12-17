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
fn unused_values_can_be_allowed() {
    let source = with("fn f() {\n  save()\n  1 + 1\n  find()\n}");
    assert_eq!(codes(&source), ["E0310", "E0310"]);
    let options = Options {
        unused_values: false,
    };
    assert_eq!(check(&source, &parse(&source), options).diagnostics, []);
}
