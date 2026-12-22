//! Messages about operators.

use crate::codes;

snapshots! {
    mixed_types: [
        body!("  let x = 1 + 2.0"),
        body!("  let x = 2.5 * (1 - 3)"),
        body!("  let x = \"a\" + 1"),
        body!("  let x = 1 == \"a\""),
    ];
    wrong_types: [
        body!("  let x = true + false"),
        body!("  let x = [1] + [2]"),
        body!("  let x = [1] < [2]"),
        "struct Player { name: String, points: Int }\n\
         fn f(a: Player, b: Player) -> Bool {\n  a > b\n}\n",
        body!("  let x = true < false"),
        body!("  let x = \"ab\" * \"c\""),
        body!("  let x = -\"a\""),
    ];
    assignments: [
        body!("  var x = 1\n  x += 1.5"),
        body!("  var x = 1.5\n  x *= 2"),
    ];
    logic: [
        body!("  let x = 1 && true"),
        body!("  let x = !\"\""),
    ];
    functions: [body!("  let x = main == main")];
    decided_later: [body!("  var xs = []\n  let x = xs == [main]")];
}

#[test]
fn correct_operators() {
    let code = body!(
        "  let a = 1 + 2 * 3 - 4 / 5 % 6\n  let b = 1.5 * -2.0 < 3.0 && \"a\" < \"b\" || !true\n\
         \x20 var c = \"a\" + \"b\"\n  c += \"c\"\n  let d = [1] == [] || [] != [2] || [[1]] == [[]]"
    );
    let found = codes(code);
    assert!(found.iter().all(|code| !code.starts_with('E')), "{found:?}");
}

#[test]
fn a_broken_operand_gives_one_error() {
    assert_eq!(
        codes(body!("  let x = oops + 1\n  let y = x * \"a\" == 2")),
        ["E0201"]
    );
}
