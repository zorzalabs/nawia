//! Checks `docs/ERRORS.md`.

use nawia_diagnostics::{Color, SourceFile, render};
use nawia_syntax::{LEXER_CODES, PARSER_CODES};
use nawia_types::CHECKER_CODES;

use crate::{all_codes, diagnostics};

pub(crate) fn nawia_blocks(text: &str) -> impl Iterator<Item = &str> {
    (text.split("```nawia\n").skip(1)).map(|block| block.split("```").next().unwrap_or(""))
}

/// Every code has an entry whose first example gives that message, and whose
/// second example gives none.
#[test]
fn error_docs() {
    let docs = include_str!("../../../../docs/ERRORS.md");
    for code in CHECKER_CODES {
        let (_, entry) = docs
            .split_once(&format!("### {code}: "))
            .unwrap_or_else(|| panic!("{code} is missing in docs/ERRORS.md"));
        let entry = entry.split("\n### ").next().unwrap_or("");
        let mut examples = nawia_blocks(entry);
        let wrong = all_codes(examples.next().expect(code));
        assert!(
            !wrong.is_empty() && wrong.iter().all(|c| c == code),
            "{code}: {wrong:?}"
        );
        assert_eq!(all_codes(examples.next().expect(code)), [""; 0], "{code}");
    }
}

/// Every code is shown in full by at least one snapshot.
#[test]
fn every_code_has_a_snapshot() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/messages/snapshots");
    let files = std::fs::read_dir(folder).expect("the folder should be there");
    // Other tests run at the same time and may write a new snapshot next to
    // an old one, or take it away again, while this one reads.
    let all: String = files
        .filter_map(|file| {
            let path = file.ok()?.path();
            let is_snapshot = path.extension().is_some_and(|end| end == "snap");
            is_snapshot.then(|| std::fs::read_to_string(path).ok())?
        })
        .collect();
    for code in CHECKER_CODES {
        assert!(all.contains(&format!("[{code}]")), "{code} has no snapshot");
    }
}

/// What the compiler says about a program, the way `nawia check` shows it.
/// Warnings are shown only if there are no errors.
fn messages(source: &str) -> String {
    let file = SourceFile::new("main.nwa", source);
    let mut found = diagnostics(source);
    if found.iter().any(|d| d.code.starts_with('E')) {
        found.retain(|d| d.code.starts_with('E'));
    }
    let shown: Vec<String> = (found.iter())
        .map(|diagnostic| render(&file, diagnostic, Color::Off))
        .collect();
    // An editor may strip spaces at the ends of lines, so there are none.
    let shown = shown.join("\n");
    let lines: Vec<&str> = shown.lines().map(str::trim_end).collect();
    lines.join("\n")
}

/// The docs with a fresh message below the first example of every entry.
fn with_messages(docs: &str) -> String {
    let mut out = String::new();
    for (index, entry) in docs.split("\n### ").enumerate() {
        if index > 0 {
            out.push_str("\n### ");
        }
        let is_code = |word: &str| {
            let word = word.trim_end_matches(':');
            LEXER_CODES.contains(&word)
                || PARSER_CODES.contains(&word)
                || CHECKER_CODES.contains(&word)
        };
        let has_code = index > 0 && entry.split(' ').next().is_some_and(is_code);
        let parts = (entry.split_once("```nawia\n"))
            .and_then(|(before, rest)| Some((before, rest.split_once("```\n")?)));
        let Some((before, (example, mut after))) = parts.filter(|_| has_code) else {
            out.push_str(entry);
            continue;
        };
        // The message from last time goes away.
        if let Some(old) = after.strip_prefix("\n```text\n") {
            after = old.split_once("\n```\n").map_or("", |(_, after)| after);
        }
        out.push_str(&format!(
            "{before}```nawia\n{example}```\n\n```text\n{}\n```\n{after}",
            messages(example)
        ));
    }
    out
}

/// How to bring the messages in the docs up to date.
const UPDATE: &str = "NAWIA_UPDATE_DOCS=1 cargo test -p nawia-types --test messages docs";

/// Below its first example, every entry shows what the compiler says about
/// it, letter for letter. `UPDATE` writes the messages into the file.
#[test]
fn docs_show_the_messages() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/ERRORS.md");
    let docs = std::fs::read_to_string(path).expect("the docs should be there");
    let fresh = with_messages(&docs);
    if std::env::var_os("NAWIA_UPDATE_DOCS").is_some() {
        std::fs::write(path, fresh).expect("the docs can be written");
        return;
    }
    for (old, new) in docs.lines().zip(fresh.lines()) {
        assert_eq!(
            old, new,
            "a message in docs/ERRORS.md is old. Run `{UPDATE}`"
        );
    }
    assert_eq!(docs.len(), fresh.len(), "run `{UPDATE}`");
}

/// Every error and warning has an example in the docs whose message ends
/// with a `help:` line, so a reader of the docs sees a way out for each.
#[test]
fn every_code_has_a_help_line_in_the_docs() {
    let docs = include_str!("../../../../docs/ERRORS.md");
    let codes = LEXER_CODES.iter().chain(PARSER_CODES).chain(CHECKER_CODES);
    for code in codes {
        let (_, entry) = docs
            .split_once(&format!("### {code}: "))
            .unwrap_or_else(|| panic!("{code} is missing in docs/ERRORS.md"));
        let entry = entry.split("\n### ").next().unwrap_or("");
        let message = (entry.split_once("```text\n"))
            .and_then(|(_, rest)| rest.split_once("\n```\n"))
            .map(|(message, _)| message)
            .unwrap_or_else(|| panic!("{code} shows no message in docs/ERRORS.md"));
        // A message with another code would be a mistake that follows from
        // the first one, and those should not exist.
        let titles = (message.lines())
            .filter(|line| line.starts_with("error[") || line.starts_with("warning["));
        for title in titles {
            assert!(
                title.contains(&format!("[{code}]")),
                "the example for {code} in the docs also gives: {title}"
            );
        }
        assert!(
            message.contains(&format!("[{code}]")),
            "the example for {code} in the docs gives no message with this code"
        );
        assert!(
            message.contains("\n  help: "),
            "the message for {code} in the docs has no `help:` line"
        );
    }
}
