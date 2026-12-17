//! Every operator, with the numbers that are most likely to go wrong.

use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use proptest::{num, strategy::Strategy, strategy::ValueTree};

use crate::engine::{both, output};

const INTS: &[i64] = &[
    0,
    1,
    -1,
    2,
    -2,
    7,
    -10,
    i32::MAX as i64,
    i32::MIN as i64,
    1 << 32,
    3037000499,
    3037000500,
    -3037000500,
    i64::MAX / 2,
    i64::MIN / 2,
    i64::MAX - 1,
    i64::MAX,
    i64::MIN + 1,
    i64::MIN,
];

const FLOATS: &[&str] = &[
    "0.0",
    "-0.0",
    "1.0",
    "-1.0",
    "0.1",
    "2.5",
    "-7.25",
    "1e308",
    "-1e308",
    "5e-324",
    "2.2250738585072014e-308",
    "9007199254740993.0",
    "(1.0 / 0.0)",
    "(-1.0 / 0.0)",
    "(0.0 / 0.0)",
];

const MATHS: &[&str] = &["+", "-", "*", "/", "%"];
const COMPARISONS: &[&str] = &["==", "!=", "<", "<=", ">", ">="];

/// Every pair of edge cases in every operator. A program ends at its first
/// panic, so each pair that panics needs a program of its own.
#[test]
fn ints() {
    let mut good = String::new();
    let mut panics = 0;
    for a in INTS {
        for b in INTS {
            for op in MATHS {
                let fits = match *op {
                    "+" => a.checked_add(*b),
                    "-" => a.checked_sub(*b),
                    "*" => a.checked_mul(*b),
                    "/" => a.checked_div(*b),
                    _ if *b == 0 => None,
                    _ => Some(a.wrapping_rem(*b)),
                };
                // With variables, and with a number in the code, which can
                // take another way through the compiler.
                let line = format!("  print(id({a}) {op} id({b}))\n  print(id({a}) {op} {b})\n");
                match fits {
                    Some(_) => good.push_str(&line),
                    None => {
                        panics += 1;
                        for line in line.lines() {
                            let seen = both(&with_id(line));
                            assert_eq!(seen.code, 101, "{line}");
                        }
                    }
                }
            }
            for op in COMPARISONS {
                good.push_str(&format!("  print(id({a}) {op} id({b}))\n"));
            }
            good.push_str(&format!("  print(min(id({a}), id({b})))\n"));
            good.push_str(&format!("  print(max(id({a}), id({b})))\n"));
        }
        good.push_str(&format!("  print(id({a}).to_float())\n"));
        match a.checked_neg() {
            Some(_) => good.push_str(&format!("  print(-id({a}))\n")),
            None => assert_eq!(both(&with_id(&format!("  print(-id({a}))"))).code, 101),
        }
    }
    output(&with_id(&good));
    assert!(panics > 100, "only {panics} panics");
}

fn with_id(code: &str) -> String {
    format!("fn id(n: Int) -> Int {{ n }}\n\nfn main() {{\n{code}\n}}\n")
}

#[test]
fn floats() {
    let mut code = String::new();
    for a in FLOATS {
        for b in FLOATS {
            for op in MATHS.iter().chain(COMPARISONS) {
                code.push_str(&format!("  print({a} {op} {b})\n"));
            }
            code.push_str(&format!("  print(min({a}, {b}))\n  print(max({a}, {b}))\n"));
        }
        code.push_str(&format!("  print(-{a})\n  print(({a}).sqrt())\n"));
    }
    let output = output(body!(code));
    for wanted in ["NaN", "-inf", "-0.0", "5e-324"] {
        assert!(output.lines().any(|line| line == wanted), "{wanted}");
    }
}

#[test]
fn bools_and_units() {
    let mut code = String::new();
    for a in [true, false] {
        for b in [true, false] {
            for op in ["==", "!=", "&&", "||"] {
                code.push_str(&format!("  print({a} {op} {b})\n"));
            }
        }
        code.push_str(&format!("  print(!{a})\n"));
    }
    code.push_str("  print(())\n  print(() == ())\n  print(() != ())\n");
    output(body!(code));
}

/// Any 64 bits can be a Float, so this also has NaN, very small and very big
/// numbers.
#[test]
fn random_floats_print_the_same() {
    let rng = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    let mut float = || num::f64::ANY.new_tree(&mut runner).expect("a Float");
    for _ in 0..5 {
        let mut code = String::new();
        let mut wanted = String::new();
        for _ in 0..1000 {
            let number = float().current();
            let text = match number {
                n if n.is_nan() => "0.0 / 0.0".to_string(),
                n if n.is_infinite() => format!("{:.1} / 0.0", n.signum()),
                n => format!("{n:?}"),
            };
            code.push_str(&format!("  print({text})\n"));
            wanted.push_str(&format!("{number:?}\n"));
        }
        assert_eq!(output(body!(code)), wanted);
    }
}
