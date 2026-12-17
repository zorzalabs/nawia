//! Messages about closures.

use crate::codes;

snapshots! {
    parameters: [
        body!("  let double = fn(x) { x * 2 }"),
        body!("  let xs = [1].map(fn(a, b) { a })"),
        body!("  let xs = [1].fold(0, fn() { 1 })"),
        body!("  let xs = [1].map(fn(x: String) { x })"),
        "fn f(g: fn(Int) -> Int) { }\nfn h() {\n  f(fn() { 1 })\n}\n",
        body!("  let x: Int = fn(a) { a }"),
    ];
    results: [
        body!("  let xs = [1].filter(fn(x) { x + 1 })"),
        body!("  let f = fn(x: Int) -> String { x }"),
        body!("  let f = fn(x: Int) {\n    if x > 1 { return 1 }\n    \"a\"\n  }"),
        body!("  let x = [1, 2].fold(\"\", fn(all, x) { all + x })"),
    ];
    calls_itself: [body!("  let fact = fn(n: Int) -> Int { if n < 2 { 1 } else { n * fact(n - 1) } }")];
    breaks: [body!("  while true {\n    [1].each(fn(x) { break })\n  }")];
    changes: [body!("  let count = 0\n  [1].each(fn(x) { count += x })")];
}

#[test]
fn correct_closures() {
    let source = "fn make_adder(n: Int) -> fn(Int) -> Int {
  fn(x) { x + n }
}
fn f(words: Array<String>) -> Int {
  var count = 0
  words.each(fn(w) {
    if w.length() > 8 { count += 1 }
  })
  let stop = fn() { panic(\"no\") }
  stop()
  let lengths = words.map(fn(w) { w.length() }).filter(fn(n) { n > 1 })
  let pairs = words.fold([], fn(all, w) { all.concat([w.length()]) })
  let nested = words.map(fn(w) { words.map(fn(v) { w + v }).join(\"\") })
  let adders = [make_adder(1), fn(x) { x * 2 }]
  adders[1](lengths[0]) + pairs[0] + nested.length() + count
}
";
    assert_eq!(codes(source), [""; 0]);
}
