//! Random programs do the same in both ways.

use proptest::prelude::*;

use crate::engine::both;

/// Numbers that overflow now and then.
fn int() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => (-10i64..10).prop_map(|n| n.to_string()),
        1 => any::<i64>().prop_map(|n| n.to_string()),
        1 => any::<i32>().prop_map(|n| n.to_string()),
        1 => prop::sample::select(vec![i64::MAX, i64::MIN]).prop_map(|n| n.to_string()),
        6 => prop::sample::select(vec!["a", "b", "c", "i"]).prop_map(str::to_string),
    ]
}

/// An expression of type Int. `a`, `b` and `c` are `var`s, and `i` is the number
/// of a loop.
fn expression() -> impl Strategy<Value = String> {
    int().prop_recursive(5, 40, 3, |inner| {
        let sign = prop::sample::select(vec!["+", "-", "*", "/", "%"]);
        prop_oneof![
            5 => (inner.clone(), sign, inner.clone()).prop_map(|(a, op, b)| format!("({a} {op} {b})")),
            1 => inner.clone().prop_map(|a| format!("-({a})")),
            1 => (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("min({a}, {b})")),
            1 => (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("max({a}, {b})")),
            1 => (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("({{ a = {a}\n {b} }})")),
            1 => (condition(inner.clone()), inner.clone(), inner)
                .prop_map(|(c, a, b)| format!("(if {c} {{ {a} }} else {{ {b} }})")),
        ]
    })
}

fn condition(int: impl Strategy<Value = String> + Clone) -> impl Strategy<Value = String> {
    let compare = prop::sample::select(vec!["==", "!=", "<", "<=", ">", ">="]);
    let comparison = (int.clone(), compare, int).prop_map(|(a, op, b)| format!("{a} {op} {b}"));
    let join = prop::sample::select(vec!["&&", "||"]);
    prop_oneof![
        comparison.clone(),
        comparison.clone().prop_map(|a| format!("!({a})")),
        (comparison.clone(), join, comparison).prop_map(|(a, op, b)| format!("({a} {op} {b})")),
    ]
}

/// Statements in a loop.
fn statements() -> impl Strategy<Value = String> {
    let var = || prop::sample::select(vec!["a", "b", "c"]);
    let assign = prop::sample::select(vec!["=", "=", "=", "+=", "-=", "*=", "/=", "%="]);
    let simple = prop_oneof![
        4 => (var(), assign, expression()).prop_map(|(v, op, e)| format!("{v} {op} {e}\n")),
        2 => expression().prop_map(|e| format!("print({e})\n")),
        1 => condition(expression().boxed()).prop_map(|c| format!("print({c})\n")),
        1 => condition(expression().boxed()).prop_map(|c| format!("if {c} {{ break }}\n")),
        1 => condition(expression().boxed()).prop_map(|c| format!("if {c} {{ continue }}\n")),
        1 => (condition(expression().boxed()), expression())
            .prop_map(|(c, e)| format!("if {c} {{ return {e} }}\n")),
    ];
    simple.prop_recursive(3, 20, 4, |inner| {
        let many = prop::collection::vec(inner, 1..4).prop_map(|all| all.concat());
        prop_oneof![
            many.clone(),
            (-2i64..3, 0i64..5, many.clone(), any::<bool>()).prop_map(|(a, b, code, inclusive)| {
                let dots = if inclusive { "..=" } else { ".." };
                format!("for i in {a}{dots}{b} {{\n{code}}}\n")
            }),
            (condition(expression().boxed()), many)
                .prop_map(|(c, code)| format!("if {c} {{\n{code}}}\n")),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(std::env::var("PROPTEST_CASES").ok().and_then(|n| n.parse().ok()).unwrap_or(200)) })]

    #[test]
    fn arithmetic(expressions in prop::collection::vec(expression(), 1..6)) {
        let prints: String = expressions.iter().map(|e| format!("  print({e})\n")).collect();
        both(body!(format!("  var a = 1\n  var b = -7\n  var c = 1000000\n  let i = 3\n{prints}")));
    }

    #[test]
    fn programs(code in statements(), a in int(), b in int()) {
        let source = format!(
            "fn f(x: Int, y: Int) -> Int {{\nvar a = x\nvar b = y\nvar c = 3\n\
             for i in 0..4 {{\n{code}}}\nprint(a)\nprint(b)\nc\n}}\n\n\
             fn main() {{\nlet a = 2\nlet b = 3\nlet c = 4\nlet i = 5\nprint(f({a}, {b}))\n}}\n"
        );
        both(&source);
    }

    /// Floats never panic, so whole programs of them come to their end.
    #[test]
    fn floats(a in any::<f64>(), b in any::<f64>(), c in -100.0..100.0f64) {
        prop_assume!(a.is_finite() && b.is_finite());
        let mut code = format!("  let a = {a:?}\n  let b = {b:?}\n  let c = {c:?}\n");
        for op in ["+", "-", "*", "/", "%", "<", "=="] {
            code.push_str(&format!("  print(a {op} b)\n  print(b {op} c)\n  print((a {op} c) == (b {op} a))\n"));
        }
        both(body!(code));
    }
}
