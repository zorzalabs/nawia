//! Whole programs: the examples from the documents, very deep ones, and
//! broken ones that must not crash the checker.

use std::time::{Duration, Instant};

use nawia_syntax::parse;
use nawia_types::tree::{ExprKind, Program, StmtKind};
use nawia_types::{Options, check};
use proptest::prelude::*;

use crate::docs::nawia_blocks;
use crate::{all_codes, codes, diagnostics};

const SPEC: &str = include_str!("../../../../docs/SPEC.md");
const README: &str = include_str!("../../../../README.md");

/// The examples from the spec, as one program.
fn spec_program() -> String {
    let blocks: Vec<&str> = nawia_blocks(SPEC).collect();
    assert!(blocks.len() > 10);
    blocks.join("\n")
}

fn program(source: &str) -> Program {
    let options = Options {
        needs_main: false,
        ..Options::default()
    };
    let checked = check(source, &parse(source), options);
    let errors: Vec<&str> = (checked.diagnostics.iter())
        .map(|diagnostic| diagnostic.title.as_str())
        .collect();
    checked
        .program
        .unwrap_or_else(|| panic!("{errors:?} in {source}"))
}

#[test]
fn spec_examples_are_correct() {
    assert_eq!(all_codes(&spec_program()), [""; 0]);
}

#[test]
fn readme_examples_are_correct() {
    for block in nawia_blocks(README) {
        assert_eq!(codes(block), [""; 0], "{block}");
    }
}

/// What the spec calls an error.
#[test]
fn spec_rules() {
    let rules = [
        ("fn f() { print(1 + 2.0) }", "E0303"),
        ("enum A { X }\nenum B { X }\nfn f() { print(X) }", "E0205"),
        ("struct S { s: S }", "E0211"),
        ("fn f() { }\nfn f() { }", "E0204"),
        ("fn f(a: Int) { a = 1 }", "E0207"),
        ("fn f(a: Int) { let a = 1 }", "E0204"),
        ("fn f() { let a = 1\n  let a = 2 }", "E0204"),
        ("fn f() -> Bool { f == f }", "E0314"),
        ("fn f(a: Int) -> Bool { 1 < a < 3 }", "E0112"),
        ("fn f(a: Int) { if a = 5 { } }", "E0111"),
        ("fn f(a: Int) { if a { } }", "E0301"),
        ("fn f() { for (a, b) in [1] { print(a + b) } }", "E0323"),
        ("fn f(m: Map<Float, Int>) { }", "E0317"),
        ("fn f() { let m = [1.5: 1] }", "E0317"),
        ("fn f() { let m = [\"a\": 1, \"a\": 2] }", "E0322"),
        ("fn f(m: Map<Int, Int>) { for x in m { } }", "E0315"),
        ("fn f() { let e = MapEntry { key: 1, value: 2 } }", "E0324"),
        ("fn f(a: Bool) -> Int { match a { true => 1 } }", "E0401"),
        (
            "fn f(a: Float) -> Int { match a { 1 => 1, _ => 2 } }",
            "E0402",
        ),
        ("fn f() { [1].first() }", "E0310"),
        ("fn f() -> Int { [1].first()? }", "E0320"),
        ("fn f() -> Result<Int, Int> { Ok([1].first()?) }", "E0311"),
        ("fn length(a: Array<Int>) -> Int { a[0] }", "E0206"),
        ("fn f() { let a = [] }", "E0302"),
        ("fn f() { print(f) }", "E0313"),
        ("fn main(a: Int) { print(a) }", "E0209"),
    ];
    for (source, code) in rules {
        let found = codes(source);
        // The parser's codes have their own tests.
        match code.starts_with("E01") {
            true => assert!(found.len() == 1 && found[0].starts_with("E01"), "{source}"),
            false => assert_eq!(found, [code], "{source}"),
        }
    }
}

#[test]
fn the_tree_is_complete() {
    let program = program(&spec_program());
    let shown = format!("{program:?}");
    for unfinished in ["Unknown(", "ty: Error", "(Error", "Error)", "Error,"] {
        assert!(!shown.contains(unfinished), "{unfinished}");
    }
    let demo = program.functions.iter().find(|f| f.name == "demo").unwrap();
    // `open("Weles").deposit(50).deposit(20)` is nothing but calls.
    let value = demo.body.value.as_ref().unwrap();
    let ExprKind::CallFunction { function, args } = &value.kind else {
        panic!("{value:?}");
    };
    assert_eq!(program.functions[function.0].name, "deposit");
    assert!(matches!(args[0].kind, ExprKind::CallFunction { .. }));
}

/// `panic` as a value is a function with the result that its use asks for.
/// A backend can't put a function into a place for functions of another type.
#[test]
fn panic_as_a_value_takes_the_type_that_is_wanted() {
    let program = program(
        "fn apply(f: fn(String), text: String) { f(text) }
fn number(f: fn(String) -> Int) -> Int { f(\"a\") }
fn f(alone: Bool) -> Int {
  let stop = panic
  let other = panic
  apply(other, \"b\")
  let chosen = if alone { panic } else { fn(text: String) { text.length() } }
  if alone { stop(\"c\") }
  number(panic) + chosen(\"d\")
}
",
    );
    let types: Vec<String> = (program.functions[2].locals.iter())
        .map(|local| format!("{}: {:?}", local.name, local.ty))
        .collect();
    assert_eq!(
        types,
        [
            "alone: Bool",
            "stop: Function([String], Never)",
            "other: Function([String], Unit)",
            "text: String",
            "chosen: Function([String], Int)",
        ]
    );
}

#[test]
fn captured_variables_are_marked() {
    let program = program(
        "fn f() -> Int {
  var count = 0
  let step = 2
  let other = 3
  let add = fn() { [1].each(fn(x) { count += x * step }) }
  add()
  count + other
}
",
    );
    let function = &program.functions[0];
    let captured: Vec<&str> = (function.locals.iter())
        .filter(|local| local.is_captured)
        .map(|local| local.name.as_str())
        .collect();
    assert_eq!(captured, ["count", "step"]);
    // The outer closure has to hand them on to the inner one.
    let StmtKind::Let { value, .. } = &function.body.statements[3].kind else {
        panic!("{function:?}");
    };
    let ExprKind::Closure(closure) = &value.kind else {
        panic!("{value:?}");
    };
    assert_eq!(closure.captures.len(), 2);
}

#[test]
fn a_dropped_value_is_a_statement() {
    let program =
        program("fn f(n: Int) {\n  match n {\n    0 => n + 1,\n    _ => print(n),\n  }\n}\n");
    let body = &program.functions[0].body;
    assert_eq!(body.value, None);
    assert_eq!(body.statements.len(), 1);
}

/// A name that is wrong in one way gives one message, however often it is used.
#[test]
fn one_mistake_gives_one_error() {
    let uses = |code: &str| code.repeat(10);
    let programs = [
        format!("fn f() {{\n{}}}\n", uses("  print(totl + 1)\n")),
        format!("fn f() {{\n{}}}\n", uses("  hepler(1, \"a\")\n")),
        format!(
            "fn f() {{\n  let x = oops\n{}}}\n",
            uses("  print(x.y + 1 - x[0])\n")
        ),
        format!(
            "fn f(p: Pont) {{\n{}}}\n",
            uses("  print(p.x * 2)\n  p.go()\n")
        ),
        format!(
            "{}\n",
            (0..10)
                .map(|i| format!("fn f{i}(p: Pont) -> Pont {{ p }}\n"))
                .collect::<String>()
        ),
        format!(
            "fn f() {{\n  let x = 1 + \"a\"\n{}}}\n",
            uses("  if x { print(x.foo()) }\n")
        ),
        format!(
            "fn f() {{\n  let x: Int = \"a\"\n{}}}\n",
            uses("  print(x + 1)\n")
        ),
        format!(
            "struct P {{ x: Nope }}\nfn f(p: P) {{\n{}}}\n",
            uses("  print(p.x + 1)\n")
        ),
        format!(
            "enum E {{ A(Nope) }}\nfn f(e: E) -> Int {{\n  match e {{ A(n) => n{} }}\n}}\n",
            uses(" + n")
        ),
        format!(
            "fn g() -> Nope {{ 1 }}\nfn f() {{\n{}}}\n",
            uses("  print(g().x)\n")
        ),
        format!("fn f() {{\n  let x = 1\n{}}}\n", uses("  x += 1\n")),
        format!(
            "fn f() {{\n  let g = fn(a) {{ a }}\n{}}}\n",
            uses("  print(g(1))\n")
        ),
        format!("fn f() {{\n{}}}\n", uses("  print(Sqare(1.0))\n")),
        format!(
            "fn f() {{\n  let x = missing()?\n{}}}\n",
            uses("  print(x.a)\n")
        ),
    ];
    for source in programs {
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}{found:#?}");
    }
}

/// What the parser has explained is not reported again by the checker.
#[test]
fn parser_errors_have_no_followers() {
    let programs = [
        "fn f(a: Bool, n: Int) { if a and n = 0 { } }",
        "fn f(a: Bool, n: Int) { if a && n = 0 && a || n = 1 { } }",
        "fn first<T>(a: Array<T>) -> T { a[0] }",
        "fn f(a) -> Int { a.b + a[0] }",
        "fn f() { let X = 1\n  print(X + 1) }",
        "fn f(n: Int) -> Int { n > 1 ? n : 2 }",
        "fn f(n: Int) -> String {\n  n < 0 ? \"minus\" : \"plus\"\n}",
        "fn f(n: Int) { var i = n\n  i++\n  print(i) }",
        "fn f() { const a = 1\n  print(a) }",
        "fn f(n: Int) -> Int { match n { 1.5 => 1, _ => 2 } }",
        "fn f() { for (let i = 0; i < 3; i++) { print(i) } }",
        "fn f(a: Int[]) -> Int { a[0] }",
        "class A { x: Int }\nfn f(a: A) -> Int { a.x }",
    ];
    for source in programs {
        let only_parser = parse(source).diagnostics;
        assert!(!only_parser.is_empty(), "{source}");
        assert_eq!(diagnostics(source), only_parser, "{source}");
    }
}

/// See the test of the same name for the parser.
fn with_small_stack(test: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new()
        .stack_size(match cfg!(debug_assertions) {
            true => 2 << 20,
            false => 1 << 20,
        })
        .spawn(test);
    thread.expect("a thread").join().expect("no stack overflow");
}

#[test]
fn deep_programs() {
    // In the middle of each one is a value of the same type as the whole.
    let pieces = [
        ("-(", "1", ")"),
        ("", "1", " + 1"),
        ("1 + (", "1", ")"),
        ("[", "1", "]"),
        ("Some(", "1", ")"),
        ("{ ", "1", " }"),
        ("id(", "1", ")"),
        ("", "1", ".id()"),
        ("", "[1]", ".map(fn(x) { x })"),
        ("if true { ", "1", " } else { 2 }"),
        ("if true { 1 } else ", "{ 2 }", ""),
        ("match 1 { 1 => ", "1", ", _ => 2 }"),
        ("match ", "1", " { 1 => 2, _ => 3 }"),
        ("[1].map(fn(x) { ", "x", " })"),
        ("fn() { ", "1", " }"),
        ("\"{", "1", "}\""),
        // A field that can't be called hides the function.
        ("p.f(", "1", ")"),
        ("p.f(1, ", "1", ")"),
        ("p.g(", "1", ")"),
        ("oops(", "1", ")"),
        ("1.oops(", "1", ")"),
        ("Oops(", "1", ")"),
        ("1 + (\"a\" + (", "1", "))"),
        ("return ", "1", ""),
        ("[if true { [", "1", "] } else { [] }]"),
    ];
    let start = "struct P { f: Int, h: Int }\nfn id(n: Int) -> Int { n }\n\
                 fn f(p: P, n: Int) -> Int { p.f + n }\nfn g(p: P, n: Int) -> Int { p.h + n }\n";
    for (before, middle, after) in pieces {
        with_small_stack(move || {
            for depth in [10, 24, 45, 94, 190] {
                let value = [&before.repeat(depth), middle, &after.repeat(depth)].concat();
                let source =
                    format!("{start}fn test(p: P) {{\n  let v = {value}\n  print(p)\n}}\n");
                let begin = Instant::now();
                diagnostics(&source);
                diagnostics(&format!("{start}let v = {value}\n"));
                let time = begin.elapsed();
                assert!(time < Duration::from_secs(20), "{before} {depth} {time:?}");
            }
        });
    }
}

#[test]
fn deep_patterns_and_types() {
    with_small_stack(|| {
        for depth in [10, 45, 90] {
            let (open, close) = ("Some(".repeat(depth), ")".repeat(depth));
            let (ty, ty_end) = ("Option<".repeat(depth), ">".repeat(depth));
            let source = format!(
                "fn f(v: {ty}Int{ty_end}) -> Int {{\n  match v {{ {open}n{close} => n }}\n}}\n"
            );
            assert_eq!(codes(&source), ["E0401"]);
            let source = source.replace(" => n }", " => n, _ => 0 }");
            assert_eq!(codes(&source), [""; 0]);
        }
    });
}

#[test]
fn long_programs_are_fast() {
    let mut source = String::from("fn f0(n: Int) -> Int { n }\n");
    for i in 1..3000 {
        source.push_str(&format!(
            "struct S{i} {{ a: Int, b: Option<S{}> }}\nfn f{i}(n: Int) -> Int {{\n  let xs = [n, {i}]\n  xs.map(fn(x) {{ f{}(x) }})[0]\n}}\n",
            i.max(2) - 1,
            i - 1
        ));
    }
    let mut long = String::from("fn long() {\n  var xs = []\n");
    for i in 0..3000 {
        long.push_str(&format!("  let a{i} = {i}\n  xs.push(a{i})\n"));
    }
    source.push_str(&long);
    source.push_str("  print(xs)\n}\n");
    let begin = Instant::now();
    assert_eq!(codes(&source), [""; 0]);
    let time = begin.elapsed();
    assert!(time < Duration::from_secs(60), "{time:?}");
}

fn check_invariants(source: &str) {
    let checked = check(source, &parse(source), Options::default());
    let has_errors = (checked.diagnostics.iter()).any(|d| d.code.starts_with('E'));
    assert_eq!(checked.program.is_none(), has_errors, "{source}");
    for diagnostic in &checked.diagnostics {
        let edits = diagnostic.help.iter().flat_map(|help| &help.edits);
        let labels = [&diagnostic.main].into_iter().chain(&diagnostic.others);
        let spans = (labels.map(|label| label.span)).chain(edits.map(|edit| edit.span));
        for span in spans {
            assert!(source.get(span.start..span.end).is_some(), "{source}");
        }
        let file = nawia_diagnostics::SourceFile::new("test.nwa", source);
        nawia_diagnostics::render(&file, diagnostic, nawia_diagnostics::Color::Off);
    }
}

/// Pieces that often give correct programs, or nearly.
const PIECES: &[&str] = &[
    "1",
    "2.5",
    "\"a\"",
    "true",
    "None",
    "Some(",
    "Ok(",
    "Err(",
    "Circle(",
    "Dot",
    "P { x: ",
    " }",
    ")",
    "(",
    "[",
    "]",
    "{ ",
    " + ",
    " == ",
    " && ",
    "-",
    "!",
    "?",
    "\n  ",
    "\n  ",
    "\n  ",
    "let a = ",
    "var b = ",
    "let c: Int = ",
    "a",
    "b",
    "c",
    "x",
    "a.",
    "b.",
    "x",
    "length()",
    "push(",
    "map(",
    "fn(x) { ",
    "first()",
    "area()",
    "area(",
    "f(",
    "g(",
    ", ",
    "b = ",
    "b += ",
    "if ",
    " else ",
    "{ ",
    "} ",
    "match ",
    " => ",
    "_",
    "for i in ",
    "0..3",
    "while ",
    "return ",
    "break",
    "print(",
    "\"{",
    "}\"",
    "Circle(r)",
    "P { x }",
    " | ",
    "a[0]",
    "b[0] = ",
    "top",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn random_code(pieces in prop::collection::vec(prop::sample::select(PIECES), 0..40)) {
        let code = pieces.concat();
        let types = "struct P { x: Int, area: Int }\nenum S { Circle(Float), Dot }\n\
                     fn area(p: P, s: S) -> Option<Int> { None }\nfn g() { }\n";
        check_invariants(&format!("{types}fn f(x: Int) -> Int {{\n  {code}\n}}\nlet top = 1\n"));
        check_invariants(&format!("{types}let top = {code}\n"));
    }

    /// Correct programs with one word replaced by another, or left out.
    #[test]
    fn damaged_programs(at in 0usize..4000, other in 0usize..4000, is_removed in any::<bool>()) {
        let source = spec_program();
        let words: Vec<(usize, &str)> = (source.match_indices(|c: char| c.is_alphanumeric()))
            .filter(|(i, _)| *i == 0 || !source[..*i].ends_with(|c: char| c.is_alphanumeric()))
            .map(|(i, _)| {
                let rest = &source[i..];
                let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
                (i, &rest[..end.unwrap_or(rest.len())])
            })
            .collect();
        let (start, word) = words[at % words.len()];
        let other = match is_removed {
            true => "",
            false => words[other % words.len()].1,
        };
        let mut damaged = source.clone();
        damaged.replace_range(start..start + word.len(), other);
        check_invariants(&damaged);
    }
}
