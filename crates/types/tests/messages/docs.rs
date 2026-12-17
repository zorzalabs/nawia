//! Checks `docs/ERRORS.md`.

use nawia_types::CHECKER_CODES;

fn nawia_blocks(text: &str) -> impl Iterator<Item = &str> {
    (text.split("```nawia\n").skip(1)).map(|block| block.split("```").next().unwrap_or(""))
}

fn codes(source: &str) -> Vec<&'static str> {
    let found = crate::diagnostics(source);
    found.iter().map(|diagnostic| diagnostic.code).collect()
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
        let wrong = codes(examples.next().expect(code));
        assert!(
            !wrong.is_empty() && wrong.iter().all(|c| c == code),
            "{code}: {wrong:?}"
        );
        assert_eq!(codes(examples.next().expect(code)), [""; 0], "{code}");
    }
}

/// Every code is shown in full by at least one snapshot.
#[test]
fn every_code_has_a_snapshot() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/messages/snapshots");
    let files = std::fs::read_dir(folder).expect("the folder should be there");
    let all: String = files
        .map(|file| std::fs::read_to_string(file.expect("a file").path()).expect("text"))
        .collect();
    for code in CHECKER_CODES {
        assert!(all.contains(&format!("[{code}]")), "{code} has no snapshot");
    }
}
