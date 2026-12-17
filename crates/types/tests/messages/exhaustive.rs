//! Messages about what a `match` covers.

use crate::{all_codes, codes, diagnostics};

const TYPES: &str = "enum Json { Null, Bool(Bool), Number(Float), List(Array<Json>) }
enum Tree { Leaf, Node(Option<Json>, Int) }
struct Point { x: Int, on: Bool }
";

/// A function that looks at a value of some type with some arms.
fn cases(ty: &str, arms: &[&str]) -> String {
    let arms = arms.join(" => 1,\n    ");
    format!("{TYPES}fn f(value: {ty}) -> Int {{\n  match value {{\n    {arms} => 1,\n  }}\n}}\n")
}

/// The first line of every message about it.
fn titles(ty: &str, arms: &[&str]) -> Vec<String> {
    let found = diagnostics(&cases(ty, arms));
    found
        .into_iter()
        .filter(|diagnostic| diagnostic.code != "W0002")
        .map(|diagnostic| diagnostic.title)
        .collect()
}

/// What the only message says is missing.
#[track_caller]
fn missing(ty: &str, arms: &[&str], expected: &str) {
    let titles = titles(ty, arms);
    assert_eq!(titles, [format!("this `match` doesn't cover {expected}")]);
}

#[track_caller]
fn complete(ty: &str, arms: &[&str]) {
    assert_eq!(titles(ty, arms), [""; 0]);
}

#[track_caller]
fn useless(ty: &str, arms: &[&str], number: usize) {
    let found = all_codes(&cases(ty, arms));
    assert_eq!(found, vec!["W0005"; number]);
}

snapshots! {
    missing_cases: [
        &cases("Json", &["Null", "Bool(_)", "Number(_)"]),
        &cases("Json", &["Null"]),
        &cases("Tree", &["Leaf", "Node(None, _)", "Node(Some(Null), _)"]),
        &cases("Int", &["0", "1..=9"]),
        &cases("Option<Int>", &["None", "Some(n) if n > 0"]),
        &cases("Float", &["n if n > 0.0"]),
        "fn f(b: Bool) -> Int { match b { true => 1 } }\n",
        "fn f(b: Option<Bool>) -> Int {\n  match b {\n    Some(true) => 1\n  }\n}\n",
        "fn f(b: Bool) -> Int { match b { } }\n",
    ];
    useless_arms: [
        &cases("Json", &["Null", "_", "Bool(_)"]),
        &cases("Option<Int>", &["none", "Some(_)"]),
        &cases("Int", &["1..=10", "5", "_"]),
        &cases("Int", &["1 | 2", "2 | 3", "_"]),
        &cases("Int", &["1..1", "_"]),
    ];
}

#[test]
fn enums() {
    complete("Json", &["Null", "Bool(_)", "Number(_)", "List(_)"]);
    complete(
        "Json",
        &["Null | Bool(true)", "Bool(false) | Number(_)", "List(_)"],
    );
    missing(
        "Json",
        &["Null", "Bool(true)", "Number(_)", "List(_)"],
        "`Bool(false)`",
    );
    complete("Tree", &["Leaf", "Node(None, _)", "Node(Some(_), _)"]);
    missing(
        "Tree",
        &["Leaf", "Node(None, _)", "Node(_, 1)"],
        "every value, for example `Node(Some(_), 0)`",
    );
    missing(
        "Option<Option<Bool>>",
        &["None", "Some(Some(true))"],
        "`Some(None)` and `Some(Some(false))`",
    );
    missing("Result<Bool, Bool>", &["Ok(true)", "Err(_)"], "`Ok(false)`");
}

#[test]
fn structs() {
    complete("Point", &["Point { x, on }"]);
    complete(
        "Point",
        &["Point { on: true, .. }", "Point { on: false, x: _ }"],
    );
    missing(
        "Point",
        &["Point { on: true, .. }"],
        "`Point { on: false, .. }`",
    );
    missing(
        "Point",
        &["Point { on: true, .. }", "Point { x: 0, .. }"],
        "every value, for example `Point { x: 1, on: false }`",
    );
}

#[test]
fn numbers() {
    let (min, max) = (i64::MIN, i64::MAX);
    complete("Int", &[&format!("{min}..=-1"), "0", &format!("1..={max}")]);
    missing(
        "Int",
        &[&format!("{min}..0"), &format!("1..={max}")],
        "every value, for example `0`",
    );
    missing(
        "Int",
        &[&format!("{min}..{max}")],
        &format!("every value, for example `{max}`"),
    );
    missing(
        "Int",
        &["-5..=5", "6", "8"],
        "every value, for example `-6`",
    );
    useless("Int", &["0..5", "5..10", "2..8", "_"], 1);
    useless("Int", &["0..5", "2..8", "_"], 0);
    useless("Int", &[&format!("5..{min}"), "_"], 1);
}

#[test]
fn texts() {
    missing(
        "String",
        &["\"a\"", "\"b\""],
        "every value, for example `\"something else\"`",
    );
    complete("String", &["\"a\"", "_"]);
    useless("String", &["\"a\"", "\"a\"", "_"], 1);
}

#[test]
fn guards() {
    missing("Bool", &["true", "false if 1 > 2"], "`false`");
    useless("Int", &["1 if 1 > 2", "1", "_"], 0);
    useless("Int", &["1", "1 if 1 > 2", "_"], 1);
}

#[test]
fn hard_tables_are_stopped() {
    let fields: Vec<String> = (0..24).map(|i| format!("a{i}: Bool")).collect();
    let mut arms = Vec::new();
    for i in 0..24 {
        let j = (i + 7) % 24;
        arms.push(format!("S {{ a{i}: true, a{j}: false, .. }} => 1"));
    }
    let source = format!(
        "struct S {{ {} }}\nfn f(s: S) -> Int {{ match s {{\n{}\n}} }}\n",
        fields.join(", "),
        arms.join("\n")
    );
    assert_eq!(codes(&source), ["E0401"]);

    let fields: Vec<String> = (0..5000).map(|i| format!("a{i}: Int")).collect();
    let ones: Vec<String> = (0..5000).map(|i| format!("a{i}: 1")).collect();
    let source = format!(
        "struct S {{ {} }}\nfn f(s: S) -> Int {{ match s {{ S {{ {} }} => 1\n_ => 2 }} }}\n",
        fields.join(", "),
        ones.join(", ")
    );
    assert_eq!(codes(&source), ["E0401"]);
}

#[test]
fn many_arms_are_fast() {
    let arms: String = (0..3000).map(|i| format!("    {i} => {i},\n")).collect();
    let source = format!("fn f(n: Int) -> Int {{\n  match n {{\n{arms}    _ => 0,\n  }}\n}}\n");
    assert_eq!(codes(&source), [""; 0]);
}
