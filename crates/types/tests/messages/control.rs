//! Messages about `if`, loops and the like.

use crate::codes;

snapshots! {
    conditions: [
        body!("  if 1 { }"),
        body!("  while \"\" { }"),
        body!("  let n = 3\n  if n % 2 { }"),
        body!("  if [1] { }"),
    ];
    branches: [
        body!("  let x = if true { 1 } else { \"one\" }"),
        body!("  let x: Int = if true { 1 } else if false { 2.5 } else { \"one\" }"),
        "fn sign(n: Int) -> Int {\n  if n < 0 { -1 }\n}\n",
        "fn sign(n: Int) -> Int {\n  if n < 0 { -1 } else { }\n}\n",
    ];
    loops: [
        body!("  for i in 10 { }"),
        body!("  for c in \"abc\" { }"),
        body!("  for i in 0..1.5 { }"),
        body!("  for i in 0..3 { i += 1 }"),
        body!("  for (k, v) in [1] { }"),
        body!("  for x in true { }"),
        body!("  let xs = []\n  for x in xs { for y in x { } }"),
    ];
    jumps: [body!("  break"), body!("  while true { }\n  continue")];
    returns: [
        "fn one() -> Int {\n  return \"one\"\n}\n",
        "fn one() -> Int {\n  return\n}\n",
    ];
}

#[test]
fn code_that_never_ends_fits_everywhere() {
    let source = "fn f(n: Int) -> Int {
  let x: Int = if n == 0 { return 1 } else { 2 }
  for i in 0..n {
    let y: String = if i == 1 { continue } else if i == 2 { break } else { \"a\" }
  }
  if n == x { return 3 } else { return 4 }
}
";
    let found = codes(source);
    assert!(found.iter().all(|code| !code.starts_with('E')), "{found:?}");
}

#[test]
fn a_broken_branch_gives_one_error() {
    let code =
        body!("  let x = if oops { 1 } else { oops }\n  let y: Int = x\n  for z in oops { z + 1 }");
    let found = codes(code);
    assert_eq!(found[0], "E0201");
    assert!(found.iter().all(|&code| code == "E0201"), "{found:?}");
}

/// `while true` without a `break` that belongs to it.
#[test]
fn endless_loops() {
    let endless = [
        "while true { if n > 1 { return n } }",
        "while (true) { }",
        "while true { while n > 1 { break } }",
        "while true { for i in 0..n { if i > 1 { break } } }",
        "while true { continue }",
        "if n > 1 { while true { } } else { n }",
        "match n { 0 => { while true { } }, _ => n }",
        "let f = fn() -> Int { while true { } }\n  f()",
    ];
    for code in endless {
        let source = format!("fn f(n: Int) -> Int {{\n  print(n)\n  {code}\n}}\n");
        assert_eq!(crate::all_codes(&source), [""; 0], "{source}");
    }
    let others = [
        "while true { break }",
        "while true { if n > 1 { break } }",
        "while true { for i in 0..n { print(i) }\n break }",
        "while n > 0 { }",
        "while !false { }",
        "for i in 0..n { print(i) }",
    ];
    for code in others {
        let source = format!("fn f(n: Int) -> Int {{\n  {code}\n}}\n");
        assert_eq!(codes(&source), ["E0301"], "{source}");
    }
}
