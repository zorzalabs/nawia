//! Messages about a program's own `to_string`, and what becomes of it.

use nawia_syntax::parse;
use nawia_types::tree::{ExprKind, Program, StmtKind};
use nawia_types::{Method, Options, check};

use crate::{all_codes, codes};

const TYPES: &str = "struct P { x: Int }\nenum E { A, B(P) }\nstruct Q { run: fn() }\n";
const BOTH: &str = "fn to_string(p: P) -> String { \"P{p.x}\" }\n\
                    fn to_string(e: E) -> String {\n  match e { A => \"A\", B(p) => \"B {p}\" }\n}\n";

fn with(code: &str) -> String {
    format!("{TYPES}{code}\n")
}

fn with_both(code: &str) -> String {
    format!("{TYPES}{BOTH}{code}\n")
}

snapshots! {
    two_for_one_type: [
        &with("fn to_string(p: P) -> String { \"a\" }\nfn to_string(q: P) -> String { \"b\" }"),
    ];
    wrong_form: [
        &with("fn to_string(p: P, digits: Int) -> String { \"a\" }"),
        &with("fn to_string(p: P) -> Int { 1 }"),
        &with("fn to_string(p: P) { }"),
        &with("fn to_string() -> String { \"a\" }"),
    ];
    wrong_uses: [
        &with_both("fn f() { print(to_string(5)) }"),
        &with_both("fn f(p: P) { print(p.to_string(1)) }"),
        &with_both("fn f() { let g = to_string }"),
        &with("fn f(q: Q) { print(q) }"),
    ];
}

#[test]
fn correct_uses() {
    let source = with_both(
        "fn f(p: P, e: E) -> Array<String> {
  print(p)
  print(\"{p} {e} {[p]}\")
  let all = [p.to_string(), e.to_string(), to_string(p), to_string(e), 5.to_string()]
  all.concat([p].map(to_string)).concat([e].map(to_string))
}
fn main() -> Result<Unit, E> { Err(A) }",
    );
    assert_eq!(all_codes(&source), [""; 0]);
}

#[test]
fn built_in_types_keep_theirs() {
    for ty in [
        "Int",
        "Float",
        "Bool",
        "String",
        "Unit",
        "Array<P>",
        "Option<P>",
        "Result<P, E>",
    ] {
        let source = with(&format!("fn to_string(v: {ty}) -> String {{ \"\" }}"));
        assert_eq!(codes(&source), ["E0206"], "{ty}");
    }
    let several =
        "fn to_string(v: Int) -> String { \"\" }\nfn to_string(v: Bool) -> String { \"\" }\n";
    assert_eq!(codes(several), ["E0206", "E0206"]);
    // Maps don't work yet, but this is no second mistake.
    assert_eq!(
        codes("fn to_string(m: Map<String, Int>) -> String { \"\" }\n"),
        ["E0317"]
    );
}

#[test]
fn a_type_with_functions_can_be_printed() {
    let own = with("fn to_string(q: Q) -> String { \"Q\" }\nfn f(q: Q) { print(\"{q} {[q]}\") }");
    assert_eq!(codes(&own), [""; 0]);
    // But it still can't be compared.
    let compare = with("fn to_string(q: Q) -> String { \"Q\" }\nfn f(q: Q) -> Bool { q == q }");
    assert_eq!(codes(&compare), ["E0314"]);
}

#[test]
fn fields_still_come_first() {
    let source = "struct S { to_string: Int }\nfn to_string(s: S) -> String { \"S\" }\n\
                  fn f(s: S) { print(s.to_string()) }\n";
    assert_eq!(codes(source), ["E0312"]);
}

#[test]
fn local_names_can_hide_it() {
    let source =
        with_both("fn f() -> Int {\n  let to_string = fn(n: Int) { n + 1 }\n  to_string(1)\n}");
    assert_eq!(codes(&source), [""; 0]);
}

fn program(source: &str) -> Program {
    let options = Options {
        needs_main: false,
        ..Options::default()
    };
    check(source, &parse(source), options)
        .program
        .expect("a correct program")
}

#[test]
fn the_tree_says_which_function_to_call() {
    let program = program(&with_both(
        "fn f(p: P, q: Array<P>) -> String {\n  print(p.to_string())\n  q.to_string()\n}",
    ));
    assert_eq!(program.structs[0].to_string.map(|id| id.0), Some(0));
    assert_eq!(program.enums[0].to_string.map(|id| id.0), Some(1));
    assert_eq!(program.structs[1].to_string, None);
    let body = &program.functions[2].body;
    let StmtKind::Expr(print) = &body.statements[0].kind else {
        panic!("{body:?}");
    };
    let ExprKind::CallBuiltIn { args, .. } = &print.kind else {
        panic!("{body:?}");
    };
    assert!(matches!(args[0].kind, ExprKind::CallFunction { function, .. } if function.0 == 0));
    // An array has only the method, which looks at the type of its items.
    let value = body.value.as_ref().expect("a value");
    assert!(matches!(
        value.kind,
        ExprKind::CallMethod {
            method: Method::ToString,
            ..
        }
    ));
}
