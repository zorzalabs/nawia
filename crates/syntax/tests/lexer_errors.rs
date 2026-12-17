//! Snapshots of every lexer error, the way a reader sees it.

use nawia_diagnostics::{Color, Diagnostic, SourceFile, render};
use nawia_syntax::{LEXER_CODES, lex, parse};

/// Renders everything that is wrong with each source.
fn show(sources: &[&str]) -> String {
    let mut out = String::new();
    for source in sources {
        let file = SourceFile::new("test.nwa", *source);
        let diagnostics = lex(source).diagnostics;
        assert!(!diagnostics.is_empty(), "no error in {source:?}");
        for diagnostic in diagnostics {
            if !out.is_empty() {
                out.push_str("\n----------\n\n");
            }
            out.push_str(&render(&file, &diagnostic, Color::Off));
        }
    }
    out
}

macro_rules! snapshots {
    ($($name:ident: $sources:expr;)*) => {
        $(
            #[test]
            fn $name() {
                insta::assert_snapshot!(show(&$sources));
            }
        )*

        /// The lexer repairs what it can, so one mistake gives one error.
        #[test]
        fn the_parser_adds_nothing() {
            for source in [$(&$sources[..]),*].concat() {
                let is_item = source.contains("fn ");
                let source = match is_item {
                    true => source.to_string(),
                    false => format!("fn main() {{\n{}\n}}\n", source.trim_end()),
                };
                let codes = |diagnostics: Vec<Diagnostic>| -> Vec<_> {
                    diagnostics.iter().map(|d| d.code).collect()
                };
                let parsed = codes(parse(&source).diagnostics);
                assert_eq!(parsed, codes(lex(&source).diagnostics), "{source}");
            }
        }

        /// No code may be left without a snapshot.
        #[test]
        fn every_code_has_a_snapshot() {
            let all = [$(show(&$sources)),*].concat();
            for code in LEXER_CODES {
                assert!(all.contains(&format!("[{code}]")), "{code} has no snapshot");
            }
        }
    };
}

snapshots! {
    unterminated_string: [
        "fn main() {\n  print(\"hello)\n}\n",
        "let name = \"Ada\nlet age = 36\n",
        "if name == \"Ada {\n  greet()\n}\n",
        "print(\"hello”)\n",
        "let s = hello\"\n",
        "let path = \"C:\\",
    ];
    wrong_quotes: [
        "let name = 'Ada'\n",
        "let name = 'say \"hi\"'\n",
        "let name = “Ada”\nlet city = “London”\n",
        "let name = “Ada\"\n",
    ];
    unclosed_interpolation: [
        "fn main() {\n  print(\"hello {name\")\n}\n",
        "print(\"a set: {\")\n",
        "let s = \"hello {name\n",
        "let s = \"{names.join(\", )}\"\n",
    ];
    unknown_escape: [
        "let path = \"C:\\docs\"\n",
        "let s = \"it\\'s\"\n",
        "let s = \"\\x41\"\n",
    ];
    bad_unicode_escape: [
        "let s = \"\\u0041\"\n",
        "let s = \"\\u{}\"\n",
        "let s = \"\\u{skull}\"\n",
        "let s = \"\\u{1F480\"\n",
        "let s = \"\\u{110000}\"\n",
        "let s = \"\\u{D83D}\"\n",
    ];
    bad_number: [
        "let x = 2nd\n",
        "let x = 1.5e + 1\n",
        "let x = 1.2.3\n",
        "let x = 1.\n",
        "let x = .5\n",
        "let x = 1__000_\n",
        "let x = 0x\n",
        "let x = 0b102\n",
        "let x = 0xfg\n",
        "let x = 0o755\n",
        "let x = 0o78\n",
        "let x = 0o\n",
        "let x = 0XFF\n",
    ];
    number_too_big: [
        "let x = 99999999999999999999\n",
        "let x = 0xffff_ffff_ffff_ffff\n",
        "let x = 1e999\n",
    ];
    unknown_character: [
        "let x = @name\n",
        "let x = a & b\n",
        "show(&x)\n",
        "let x = 2 ^ 8\n",
        "let x = $name\n",
        "let x = `name`\n",
        "let x = don't\n",
        "let x = \0\n",
        "let x = 👩‍🚀\n",
        "let x = @@@@@@@@@@@@@@\n",
    ];
    lookalike: [
        "let x = a – b\n",
        "let ok = a ≤ b\n",
        "let\u{a0}x = 1\nlet\u{a0}y = 2\n",
        "let x\u{200b} = 1\n",
        "print（1）\n",
    ];
    non_ascii_name: [
        "let żółw = 1\nprint(żółw)\nprint(żółw + 1)\n",
        "let имя = 1\n",
        "let n\u{430}me = 1\n",
    ];
    semicolon: [
        "let a = 1;\n",
        "  let a = 1; let b = 2\n",
        "a;\nb;\nc;\nd;\ne;\n",
    ];
    block_comment: [
        "let a = 1 /* one */\n",
        "/*\n * Adds two\n * numbers.\n */\nfn add() {}\n",
        "f(/* x */ 1)\n",
        "/* no end\nlet a = 1\n",
    ];
    hash_comment: [
        "# Adds two numbers\nfn add() {}\n",
    ];
    several_mistakes: [
        "fn main() {\n  let a = 'x';\n  let b = 1. + .5;\n  print(\"a is {a\");\n  print(\"b is \\b);\n}\n",
    ];
}
