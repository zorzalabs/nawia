//! Checks code that comes in pieces.

use nawia_diagnostics::{Color, SourceFile, render};
use nawia_types::{Added, Session};
use proptest::prelude::*;

/// Adds inputs that have to be correct.
fn session(inputs: &[&str]) -> Session {
    inputs.iter().fold(Session::default(), |session, input| {
        let added = session.add(input);
        assert!(added.code.is_some(), "{input}\n{}", messages(&added));
        added.session
    })
}

fn messages(added: &Added) -> String {
    let file = SourceFile::new("repl", added.session.source());
    let messages = added.diagnostics.iter();
    let messages: Vec<String> = messages.map(|d| render(&file, d, Color::Off)).collect();
    messages.join("\n")
}

/// The type of the value of the last input.
fn type_after(inputs: &[&str]) -> Option<String> {
    let (last, before) = inputs.split_last().expect("at least one");
    let added = session(before).add(last);
    let code = added.code.as_ref();
    code.unwrap_or_else(|| panic!("{last}\n{}", messages(&added)))
        .value_type
        .clone()
}

fn codes_after(inputs: &[&str]) -> Vec<&'static str> {
    let (last, before) = inputs.split_last().expect("at least one");
    let added = session(before).add(last);
    added.diagnostics.iter().map(|d| d.code).collect()
}

#[test]
fn values_have_types() {
    for (input, wanted) in [
        ("1 + 2", "Int"),
        ("[1.5]", "Array<Float>"),
        ("Some(\"a\")", "Option<String>"),
        ("()", "Unit"),
        ("fn(x: Int) { x > 1 }", "fn(Int) -> Bool"),
        ("print(1)", "Unit"),
        ("print", "fn(_)"),
        // Nothing decides the rest, and nobody needs to know.
        ("None", "Option<_>"),
        ("Ok(1)", "Result<Int, _>"),
        ("[]", "Array<_>"),
        ("[Err([])]", "Array<Result<_, Array<_>>>"),
        ("if true { 1 } else { 2 }", "Int"),
        ("match 1 { _ => \"a\" }", "String"),
    ] {
        assert_eq!(type_after(&[input]).as_deref(), Some(wanted), "{input}");
    }
    assert_eq!(type_after(&["let x = 1"]), None);
    assert_eq!(type_after(&["// nothing"]), None);
}

#[test]
fn inputs_build_on_each_other() {
    let inputs = [
        "struct Point { x: Int, y: Int }",
        "let p = Point { x: 1, y: 2 }",
        // A `let` is a constant, as in a file.
        "fn sum() -> Int { p.x + p.y }",
        "var total = sum()",
        "total += 1",
        "let add = fn(n: Int) { total += n }",
        "add(5)",
        "enum Shape { Dot(Point), Nothing }",
        "fn to_string(s: Shape) -> String { \"shape\" }",
        "[Dot(p), Nothing]",
    ];
    assert_eq!(type_after(&inputs).as_deref(), Some("Array<Shape>"));
}

#[test]
fn unused_things_are_fine() {
    for input in ["[1].first()", "Some(1)", "1 == 2", "let x = 1", "var y = 2"] {
        assert_eq!(codes_after(&[input]), [""; 0], "{input}");
    }
    // Inside of a function they still look like a mistake.
    let input = "fn f() { let x = 1 }";
    assert_eq!(codes_after(&[input]), ["W0002"]);
}

#[test]
fn names_can_be_declared_again() {
    let types = |inputs: &[&str]| type_after(inputs).expect("a value");
    assert_eq!(types(&["let x = 1", "let x = \"a\"", "x"]), "String");
    assert_eq!(types(&["var x = 1", "let x = x.to_float()", "x"]), "Float");
    assert_eq!(
        types(&["let x = 1", "var x = [x]", "x[0] = 2", "x"]),
        "Array<Int>"
    );
    assert_eq!(types(&["let f = 1", "fn f() -> Int { 1 }", "f()"]), "Int");
    assert_eq!(types(&["fn f() -> Int { 1 }", "var f = true", "f"]), "Bool");
    assert_eq!(types(&["enum A { X, Y }", "enum A { Y, X }", "X"]), "A");
    assert_eq!(types(&["enum A { X }", "enum B { X }", "A.X"]), "A");
    assert_eq!(
        types(&[
            "struct P { x: Int }",
            "struct P { y: P2 }\nstruct P2 { z: Int }",
            "P2 { z: 1 }"
        ]),
        "P2"
    );
    // Twice in one input is still a mistake.
    assert_eq!(codes_after(&["fn f() { }\nfn f() { }"]), ["E0204"]);
    assert_eq!(codes_after(&["struct P { p: P }"]), ["E0211"]);
    assert_eq!(
        codes_after(&["struct Q { x: Int }", "struct P { q: Q, p: P }"]),
        ["E0211"]
    );
}

/// Old code was checked with the old types, so it must not get the new ones.
#[test]
fn old_code_keeps_what_it_was_checked_with() {
    let before = session(&["fn f() -> Int { 1 }", "fn g() -> Int { f() }"]);

    let added = before.add("fn f() -> Int { 2 }");
    assert_eq!(added.notes, [""; 0]);
    let functions = &added.session.program().functions;
    assert_eq!(functions[0], functions[2], "the old one has the new code");

    let added = before.add("fn f() -> String { \"a\" }");
    assert_eq!(
        added.notes,
        ["`f` has other types now. Functions from before still use the old one."]
    );
    let functions = &added.session.program().functions;
    assert_ne!(functions[0], functions[2]);

    let before = session(&["struct P { x: Int }", "let p = P { x: 1 }"]);
    let added = before.add("struct P { x: String }");
    assert_eq!(
        added.notes,
        ["`P` is a new type now. Values from before still have the old one."]
    );
    let after = added.session.add("p.x + 1");
    assert_eq!(after.diagnostics, []);
}

#[test]
fn own_to_string_can_be_replaced() {
    let one = "fn to_string(p: P) -> String { \"one\" }";
    let two = "fn to_string(p: P) -> String { \"two\" }";
    let after = session(&["struct P { x: Int }", one, two]);
    let program = after.program();
    assert_eq!(program.structs[0].to_string.expect("an own one").0, 1);
    assert_eq!(
        codes_after(&["struct P { x: Int }", &format!("{one}\n{two}")]),
        ["E0204"]
    );
}

/// The messages can point at earlier inputs.
#[test]
fn messages_show_the_session() {
    let before = session(&[
        "let name = \"a\"",
        "var count = 1",
        "fn f(n: Int) { print(n) }",
    ]);
    let shown = [
        "name = \"b\"",
        "f(name)",
        "fn g() -> Int { count }",
        "let x = [",
        "nme",
    ]
    .map(|input| messages(&before.add(input)));
    insta::assert_snapshot!(shown.join("\n----------\n\n"));
}

#[test]
fn a_mistake_changes_nothing() {
    let before = session(&["let x = 1"]);
    let added = before.add("let x = oops");
    assert!(added.code.is_none());
    assert_eq!(
        before.add("x").code.expect("fine").value_type.as_deref(),
        Some("Int")
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    /// However strange the inputs are, nothing crashes.
    #[test]
    fn any_inputs(
        inputs in prop::collection::vec(
            prop::collection::vec(
                prop::sample::select(vec![
                    "fn f(", "fn f() { ", "fn f() -> Int { 1 }", "struct P { x: Int }",
                    "struct P { p: P }", "enum E { A, B(Int) }", "enum E { B, A }", "let x = ",
                    "var x = ", "let f = ", "x", "f", "f()", "P { x: 1 }", "A", "B(1)", "1", "\"a\"",
                    "[", "]", "(", ")", "{", "}", "=", "+", "+=", ".", ",", "\n", "return", "?",
                    "fn to_string(p: P) -> String { \"p\" }", "match x { ", "A => 1", "fn(x) { x }",
                    "None", "while true { ", "break", "_", ".push(1)",
                ]),
                0..5,
            ),
            1..6,
        )
    ) {
        let mut session = Session::default();
        for input in inputs {
            let added = session.add(&input.join(" "));
            messages(&added);
            if added.code.is_some() {
                session = added.session;
            }
        }
    }
}
