//! Programs that have to stop. `panic_message` checks that the whole message is
//! that of the interpreter, so a few words are enough here.

use crate::engine::{both, panic_message};

/// Runs `code` with a few numbers that overflow easily.
fn message(code: &str) -> String {
    panic_message(&format!(
        "fn main() {{\n  var big = 9223372036854775807\n  var small = -big - 1\n  \
         var one = 1\n  var zero = 0\n{code}\n}}\n"
    ))
}

#[test]
fn overflow_in_every_operator() {
    for (code, title, values) in [
        (
            "big + one",
            "addition is too big",
            "9223372036854775807 + 1",
        ),
        ("small + small", "addition is too small", "808 + -9223"),
        ("one - small", "subtraction is too big", "1 - -9223"),
        ("zero - small", "subtraction is too big", "0 - -9223"),
        ("small - one", "subtraction is too small", "808 - 1"),
        ("small * small", "multiplication is too big", "808 * -9223"),
        ("big * small", "multiplication is too small", "807 * -9223"),
        ("small / -one", "division is too big", "808 / -1"),
        ("-small", "negation is too big", "-(-9223372036854775808)"),
        ("big / zero", "can't be divided by zero", "807 / 0"),
        ("-one % zero", "can't be divided by zero", "-1 % 0"),
        ("one / 0", "can't be divided by zero", "1 / 0"),
        ("one % 0", "can't be divided by zero", "1 % 0"),
    ] {
        let message = message(&format!("  print({code})"));
        assert!(
            message.contains(title) && message.contains(values),
            "{message}"
        );
    }
}

#[test]
fn overflow_in_assignments() {
    for code in [
        "  big += one",
        "  small -= one",
        "  big *= small",
        "  small /= -one",
        "  one %= zero",
        "  one /= zero",
    ] {
        message(code);
    }
}

/// The message is about the part that failed, wherever it is.
#[test]
fn exact_spans() {
    for code in [
        "  print(1 + (2 * (big + 3)) - 4)",
        "  print(big + 0 + 1 + 2)",
        "  print(\n    big\n      + 1\n  )",
        "  print(\n    big +\n\n\n\n\n\n      1\n  )",
        "  print(big + one) // żółć 💀\t\u{200b}",
        "  for i in 0..10 { print(100 / (5 - i)) }",
        "  if one / zero == 0 && one / 0 == 0 { }",
    ] {
        message(code);
    }
}

/// The compiler puts unusual characters where the numbers will be. If the
/// program has the same ones, they have to stay.
#[test]
fn characters_that_stand_for_numbers() {
    let message = message("  print(big + one) // \u{e000} \u{e001} \u{e002}");
    assert!(
        message.contains("// \u{e000} \u{e001} \u{e002}"),
        "{message}"
    );
}

#[test]
fn output_before_a_panic_stays() {
    let seen = both(body!("  print(1)\n  print(2 / { 0 })\n  print(3)"));
    assert_eq!((seen.output.as_str(), seen.code), ("1\n", 101));
}
