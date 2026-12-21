//! Checks `docs/ERRORS.md`.

use nawia_types::CHECKER_CODES;

use crate::all_codes;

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
