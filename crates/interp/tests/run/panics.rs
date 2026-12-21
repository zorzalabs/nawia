//! Programs that have to stop. The snapshots show the messages in full.

use insta::assert_snapshot;

use crate::{message, messages};

/// One statement in `main`.
fn all(lines: &[&str]) -> String {
    let sources: Vec<String> = lines.iter().map(|line| body!(line).clone()).collect();
    let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
    messages(&sources)
}

#[test]
fn overflow() {
    let in_function = |code: &str| {
        format!(
            "fn main() {{\n  let big = 9223372036854775807\n  let small = -big - 1\n  let one = 1\n  print({code})\n}}\n"
        )
    };
    let sources = [
        "big + one",
        "small + small",
        "small - one",
        "one - small",
        "big * small",
        "small * small",
        "small / -one",
        "-small",
    ]
    .map(in_function);
    // The program uses all its variables only in some of them, but warnings
    // don't matter here.
    assert_snapshot!(messages(&sources.each_ref().map(String::as_str)));
}

/// The marks are below the part that failed, and not below all of it.
#[test]
fn exact_spans() {
    assert_snapshot!(messages(&[
        "fn main() {\n  let big = 9223372036854775807\n  print(1 + (2 * (big + 3)) - 4)\n}\n",
        "fn main() {\n  let big = 9223372036854775807\n  print(big + 0 + 1 + 2)\n}\n",
        "fn main() {\n  let zero = 0\n  print(\"{1 + 1} {10 / zero}\")\n}\n",
        "fn main() {\n  let big = 9223372036854775807\n  print(\n    big\n      + 1\n  )\n}\n",
    ]));
}

#[test]
fn by_zero() {
    assert_snapshot!(messages(&[
        "fn main() {\n  let zero = 0\n  print(7 / zero)\n}\n",
        "fn main() {\n  let zero = 0\n  print(-7 % zero)\n}\n",
    ]));
}

#[test]
fn by_the_program() {
    assert_snapshot!(messages(&[
        "fn main() {\n  panic(\"the file is empty\")\n}\n",
        "fn main() {\n  panic(\"two\\nlines\")\n}\n",
        "fn main() {\n  panic(\"\")\n}\n",
    ]));
}

#[test]
fn a_missing_key() {
    assert_snapshot!(messages(&[
        "fn main() {\n  let ages = [\"Ada\": 36]\n  print(ages[\"Alan\"])\n}\n",
        "fn main() {\n  var ages = [\"Ada\": 36]\n  ages[\"Alan\"] += 1\n}\n",
        "fn main() {\n  var lists = [1: [1]]\n  lists[2].push(3)\n}\n",
        "fn main() {\n  var grid = [true: [1: \"a\"]]\n  grid[false][1] = \"b\"\n}\n",
        "fn main() {\n  let long = \"x\".repeat(100)\n  print([\"a\": 1][long])\n}\n",
    ]));
}

#[test]
fn endless_recursion() {
    let message =
        message("fn f(n: Int) -> Int {\n  1 + f(n + 1)\n}\n\nfn main() {\n  print(f(0))\n}\n");
    // How deep it gets depends on the machine.
    let count = message.split("inside of ").nth(1).expect("a count");
    let count = count.split(' ').next().expect("a count");
    assert!(count.parse::<usize>().expect("a number") > 500, "{message}");
    assert_snapshot!(message.replace(count, "[many]"));
}

#[test]
fn own_to_string_without_an_end() {
    let message = message(
        "struct Money { cents: Int }\n\n\
         fn to_string(money: Money) -> String {\n  \"{money} zł\"\n}\n\n\
         fn main() {\n  print([Money { cents: 1 }])\n}\n",
    );
    assert!(message.contains("calls are nested too deeply"), "{message}");
    assert!(message.contains("test.nwa:4:5"), "{message}");
}

#[test]
fn no_item() {
    assert_snapshot!(messages(&[
        "fn main() {\n  let xs = [1, 2, 3]\n  print(xs[0] + xs[3])\n}\n",
        "fn main() {\n  let xs = [5]\n  print(xs[-1])\n}\n",
        "fn main() {\n  let xs: Array<Int> = []\n  print(xs[0])\n}\n",
        "fn main() {\n  var grid = [[1, 2], [3, 4]]\n  grid[1][2] = 5\n}\n",
        "fn main() {\n  var grid = [[1, 2], [3, 4]]\n  grid[2][0] += 5\n}\n",
    ]));
}

#[test]
fn overflow_in_an_assignment() {
    assert_snapshot!(messages(&[
        "fn main() {\n  var big = [9223372036854775807]\n  big[0] += 1\n}\n",
    ]));
}

#[test]
fn methods_of_arrays() {
    assert_snapshot!(all(&[
        "  var xs = [1, 2]\n  xs.insert(4, 3)",
        "  var xs: Array<Int> = []\n  xs.insert(-1, 3)",
        "  var xs = [1, 2]\n  xs.remove(2)",
        "  print([1, 2].slice(1, 3))",
        "  print([1, 2].slice(2, 1))",
    ]));
}

#[test]
fn methods_of_strings() {
    assert_snapshot!(all(&[
        "  print(\"żółw\".slice(-1, 2))",
        "  print(\"\".code_point())",
    ]));
}

#[test]
fn failed_expect() {
    assert_snapshot!(all(&[
        "  let xs: Array<Int> = []\n  print(xs.first().expect(\"there should be a score\"))",
        "  let x: Result<Int, String> = Err(\"no file\")\n  print(x.expect(\"can't start\") + 1)",
        "  let x: Result<Int, Array<Int>> = Err([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18])\n  print(x.expect(\"too long\"))",
        "  let x: Result<Int, fn()> = Err(fn() { })\n  print(x.expect(\"a function\"))",
    ]));
}

#[test]
fn methods_of_numbers() {
    assert_snapshot!(all(&[
        "  let smallest = -9223372036854775807 - 1\n  print(smallest.abs())",
        "  let base = 10\n  print(base.pow(19))",
        "  let base = -10\n  print(base.pow(19))",
        "  let exponent = -2\n  print(2.pow(exponent))",
        "  let nothing = 0.0 / 0.0\n  print(nothing.to_int())",
        "  print(1e19.to_int())",
        "  print((-1e300).to_int())",
        "  print(9223372036854775808.0.to_int())",
        "  print((1.0 / 0.0).to_int())",
        "  let digits = 101\n  print(1.5.to_fixed(digits))",
        "  print(1.5.to_fixed(-1))",
        "  print(\"abc\".repeat(1000000000))",
    ]));
}
