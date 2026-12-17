//! Programs that have to stop. The snapshots show the messages in full.

use insta::assert_snapshot;

use crate::{message, messages};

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
