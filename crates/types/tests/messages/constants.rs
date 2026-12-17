//! Messages about constants.

use crate::{all_codes, codes};

snapshots! {
    not_constant: [
        "let a = print(1)\n",
        "let a = 1\nlet b = \"a is {a}\"\n",
        "fn f() -> Int { 1 }\nlet g = f\n",
        "let a = if true { 1 } else { 2 }\n",
    ];
    circles: ["let a = a + 1\n", "let a = b * 2\nlet b = c + 1\nlet c = [a]\n"];
    numbers: [
        "let a = 9223372036854775807\nlet b = a + 1\n",
        "let a = 2 - 2\nlet b = [1 % a]\n",
    ];
    types: [
        "let a: String = 1 + 1\n",
        "let a = 1\nlet b = a + 1.5\n",
        "let a = 1\nfn f() -> String { a }\n",
        "let a = 1\nfn f() { a = 2 }\n",
        "let a = 1\nfn f() { a(2) }\n",
        "let a = 1\nlet a = 2\n",
        "fn a() { }\nlet a = 2\n",
        "let empty = []\n",
    ];
}

#[test]
fn correct_constants() {
    let source = "let area = width * height
let width: Int = 4
let height = -3 % 2
struct Point { x: Float, y: Float }
enum Shape { Dot, Circle(Point, Float) }
let start = Point { x: pi, y: -1.0 }
let shapes = [Dot, Circle(start, 2.0)]
let name: Option<String> = None
let is_big = area > 10 && !(width == 3)
let empty: Array<Int> = []
fn main() { print(area + width) }
";
    assert_eq!(all_codes(source), [""; 0]);
    // A local variable may hide a constant.
    let hidden = "let a = 1\nfn f() -> String {\n  let a = \"b\"\n  a\n}\n";
    assert_eq!(all_codes(hidden), [""; 0]);
}

#[test]
fn one_broken_constant_gives_one_error() {
    let source = "let a = f()\nlet b = a + 1\nfn g() -> String { a + b }\nfn f() -> Int { 1 }\n";
    assert_eq!(codes(source), ["E0210"]);
    assert_eq!(codes("let a = b\nlet b = a\nlet c = a + 1\n"), ["E0210"]);
    assert_eq!(codes("let a = 1 / 0\nlet b = a + 1\n"), ["E0212"]);
}

#[test]
fn long_chains_are_fine() {
    let mut source = String::from("let a0 = 1\n");
    for i in 1..20_000 {
        source.insert_str(0, &format!("let a{i} = a{} + 1\n", i - 1));
    }
    assert_eq!(codes(&source), [""; 0]);
}
