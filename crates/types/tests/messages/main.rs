//! Tests of the messages, the way a reader sees them.

/// A test with a snapshot of the messages for some programs.
macro_rules! snapshots {
    ($($name:ident: $sources:expr;)*) => {
        $(
            #[test]
            fn $name() {
                insta::assert_snapshot!(crate::show(&$sources));
            }
        )*
    };
}

/// Puts statements into a function.
macro_rules! body {
    ($code:literal) => {
        concat!("fn main() {\n", $code, "\n}\n")
    };
}

mod calls;
mod closures;
mod constants;
mod control;
mod declarations;
mod docs;
mod entry;
mod exhaustive;
mod maps;
mod matches;
mod methods;
mod operators;
mod programs;
mod question;
mod structs;
mod to_string;
mod unused;
mod values;
mod variants;

use nawia_diagnostics::{Color, Diagnostic, SourceFile, render};
use nawia_syntax::parse;
use nawia_types::{Options, check};

/// Everything that is wrong with a program. Most programs in these tests have
/// no `main`.
fn diagnostics(source: &str) -> Vec<Diagnostic> {
    let options = Options {
        needs_main: false,
        ..Options::default()
    };
    check(source, &parse(source), options).diagnostics
}

/// Renders everything that is wrong with each source.
fn show(sources: &[&str]) -> String {
    let mut out = String::new();
    for source in sources {
        let file = SourceFile::new("test.nwa", *source);
        let diagnostics = diagnostics(source);
        assert!(!diagnostics.is_empty(), "nothing is wrong with {source:?}");
        for diagnostic in diagnostics {
            if !out.is_empty() {
                out.push_str("\n----------\n\n");
            }
            out.push_str(&render(&file, &diagnostic, Color::Off));
        }
    }
    out
}

/// The codes of everything that is wrong with a program.
fn all_codes(source: &str) -> Vec<&'static str> {
    diagnostics(source).iter().map(|d| d.code).collect()
}

/// The codes of all errors in a program.
fn codes(source: &str) -> Vec<&'static str> {
    let mut codes = all_codes(source);
    codes.retain(|code| code.starts_with('E'));
    codes
}
