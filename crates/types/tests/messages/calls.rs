//! Messages about calls.

use crate::codes;

const GCD: &str = "fn gcd(a: Int, b: Int) -> Int {
  if b == 0 { a } else { gcd(b, a % b) }
}
";

snapshots! {
    wrong_type: [
        &[GCD, "fn f() -> Int {\n  gcd(1, \"2\")\n}\n"].concat(),
        "fn apply(f: fn(Int) -> Int) -> Int {\n  f(true)\n}\n",
        &[GCD, "fn f() -> String {\n  gcd(1, 2)\n}\n"].concat(),
        &[GCD, "fn f() -> Int {\n  let g: fn(Int) -> Int = gcd\n  g(1)\n}\n"].concat(),
        "fn greet(name: String) {\n  print(name)\n}\nfn f() {\n  greet([\"Ada\"])\n}\n",
    ];
    wrong_count: [
        &[GCD, "fn f() -> Int {\n  gcd(1)\n}\n"].concat(),
        &[GCD, "fn f() -> Int {\n  gcd()\n}\n"].concat(),
        &[GCD, "fn f() -> Int {\n  gcd(1, 2, 3, 4)\n}\n"].concat(),
        "fn apply(f: fn(Int) -> Int) -> Int {\n  f()\n}\n",
    ];
    not_a_function: [
        body!("  let x = 1\n  x(2)"),
        "fn size() -> Int { 1 }\nfn f(size: Int) -> Int {\n  size()\n}\n",
        body!("  \"a\"(2)"),
    ];
    unknown: [&[GCD, "fn f() -> Int {\n  gdc(1, 2)\n}\n"].concat()];
    forgotten_call: ["fn one() -> Int { 1 }\nfn f() -> Int {\n  one\n}\n"];
}

#[test]
fn the_order_of_functions_does_not_matter() {
    let source = "fn a(n: Int) -> Int { b(n) }\nfn b(n: Int) -> Int { c()(n) }\n\
                  fn c() -> fn(Int) -> Int { a }\n";
    assert_eq!(codes(source), [""; 0]);
}

#[test]
fn a_broken_call_still_checks_its_values() {
    assert_eq!(codes(body!("  oops(1 + \"a\")")), ["E0201", "E0303"]);
}
