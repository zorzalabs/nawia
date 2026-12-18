//! What can't be compiled yet gives a message, and never a broken module.

use insta::assert_snapshot;
use nawia_codegen::{CODEGEN_CODES, compile};
use nawia_diagnostics::{Color, SourceFile, render};

use crate::engine::checked;

fn messages(source: &str) -> String {
    let file = SourceFile::new("test.nwa", source);
    let missing = compile(&checked(&file), &file).expect_err("it can't be compiled");
    let messages: Vec<String> = (missing.iter())
        .map(|message| render(&file, message, Color::Off))
        .collect();
    messages.join("\n")
}

#[test]
fn one_kind() {
    assert_snapshot!(messages(
        "fn distance(a: Int, b: Int) -> Int {\n  (a - b).abs()\n}\n\n\
         fn main() {\n  print(distance(1, 5))\n}\n"
    ));
}

/// One message for each kind of thing, and nothing is said twice.
#[test]
fn everything() {
    assert_snapshot!(messages(include_str!("missing.nwa")));
}

#[test]
fn every_code_is_in_the_docs() {
    let docs = include_str!("../../../../docs/ERRORS.md");
    for code in CODEGEN_CODES {
        let (_, entry) = docs.split_once(&format!("### {code}: ")).expect(code);
        let mut examples = entry.split("```nawia\n").skip(1);
        let mut example = || examples.next().and_then(|rest| rest.split("```").next());
        assert!(messages(example().expect(code)).contains(code));
        // The second one shows how to do without it.
        let file = SourceFile::new("test.nwa", example().expect(code));
        assert!(compile(&checked(&file), &file).is_ok(), "{code}");
    }
}
