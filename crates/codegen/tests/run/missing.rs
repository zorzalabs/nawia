//! What can't be compiled yet gives a message, and never a broken module.

use insta::assert_snapshot;
use nawia_codegen::{CODEGEN_CODES, compile};
use nawia_diagnostics::{Color, SourceFile, render};

use crate::engine::{checked, output};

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
        "fn sum(numbers: Array<Int>) -> Int {\n  numbers[0] + numbers[1]\n}\n\n\
         fn main() {\n  print(sum([1, 2]))\n}\n"
    ));
}

/// One message for each kind of thing, and nothing is said twice.
#[test]
fn everything() {
    assert_snapshot!(messages(include_str!("missing.nwa")));
}

/// Each example either does the same in both ways, or gives these errors.
#[test]
fn the_examples() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut works = Vec::new();
    for file in std::fs::read_dir(folder).expect("the folder should be there") {
        let path = file.expect("a file").path();
        if path.extension().is_none_or(|extension| extension != "nwa") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("text");
        let file = SourceFile::new("test.nwa", source.as_str());
        match compile(&checked(&file), &file) {
            Ok(_) => {
                let wanted = std::fs::read_to_string(path.with_extension("out"));
                assert_eq!(output(&source), wanted.expect("the output"));
                works.push(path.file_stem().expect("a name").to_owned());
            }
            Err(missing) => assert!(missing.iter().all(|error| error.code == "E0501")),
        }
    }
    works.sort();
    assert_eq!(works, ["fizzbuzz", "primes"]);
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
