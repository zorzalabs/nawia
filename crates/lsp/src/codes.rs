//! Where each code is explained in `docs/ERRORS.md`.
//!
//! A test writes this file from the headings of that page. If the test
//! fails, run it again with `UPDATE_DOCS=1`.

/// For each code, the part of the link behind the `#`.
pub(crate) const ANCHORS: &[(&str, &str)] = &[
    ("E0001", "e0001-a-string-never-ends"),
    ("E0002", "e0002-wrong-quotes"),
    ("E0003", "e0003-a--in-a-string-is-never-closed"),
    ("E0004", "e0004-unknown-escape"),
    ("E0005", "e0005-bad-unicode-escape"),
    ("E0006", "e0006-bad-number"),
    ("E0007", "e0007-number-too-big"),
    ("E0008", "e0008-unknown-character"),
    ("E0009", "e0009-lookalike-character"),
    ("E0010", "e0010-a-letter-that-names-cant-use"),
    ("E0011", "e0011-semicolon"),
    ("E0012", "e0012-block-comment"),
    ("E0013", "e0013-comment-with-"),
    ("E0101", "e0101-something-is-missing-or-cant-stand-here"),
    ("E0102", "e0102-two-statements-on-one-line"),
    ("E0103", "e0103-a-bracket-is-never-closed"),
    ("E0104", "e0104-a-bracket-too-many-or-the-wrong-one"),
    ("E0105", "e0105-missing-braces"),
    ("E0106", "e0106-missing-comma"),
    ("E0107", "e0107--inside-an-expression"),
    ("E0108", "e0108-chained-comparison"),
    ("E0109", "e0109-and-or-not"),
    ("E0110", "e0110-null"),
    ("E0111", "e0111-a-word-from-another-language"),
    ("E0112", "e0112--and---"),
    ("E0113", "e0113-missing-type"),
    ("E0114", "e0114-capital-or-lowercase-letter"),
    ("E0115", "e0115-a-closure-from-another-language"),
    ("E0116", "e0116-a-range-as-a-value"),
    ("E0117", "e0117-empty-braces-in-a-string"),
    ("E0118", "e0118-this-cant-get-a-new-value"),
    ("E0119", "e0119-code-in-the-wrong-place"),
    ("E0120", "e0120--"),
    ("E0121", "e0121-nested-too-deeply"),
    ("E0122", "e0122-a-type-from-another-language"),
    ("E0123", "e0123-this-is-not-a-pattern"),
    ("E0124", "e0124-a-struct-without-all-its-fields"),
    ("E0125", "e0125-nothing-in-a-declaration"),
    ("E0126", "e0126-a-for-from-another-language"),
    ("E0127", "e0127-tuples"),
    ("E0128", "e0128-a-misspelled-keyword"),
    ("E0201", "e0201-unknown-name"),
    ("E0202", "e0202-unknown-type"),
    ("E0203", "e0203-unknown-variant"),
    ("E0204", "e0204-two-things-with-the-same-name"),
    ("E0205", "e0205-several-variants-with-the-same-name"),
    ("E0206", "e0206-a-function-that-a-method-hides"),
    ("E0207", "e0207-this-cant-change"),
    ("E0208", "e0208-break-or-continue-outside-of-a-loop"),
    ("E0209", "e0209-a-missing-or-wrong-main"),
    ("E0210", "e0210-a-constant-without-a-fixed-value"),
    ("E0211", "e0211-a-struct-that-contains-itself"),
    ("E0212", "e0212-a-constant-that-cant-be-worked-out"),
    ("E0213", "e0213-a-to_string-of-the-wrong-form"),
    ("E0301", "e0301-wrong-type"),
    ("E0302", "e0302-a-type-that-nothing-decides"),
    ("E0303", "e0303-an-operator-on-the-wrong-types"),
    ("E0304", "e0304-unknown-method"),
    ("E0305", "e0305-unknown-field"),
    ("E0306", "e0306-too-many-or-too-few-values"),
    ("E0307", "e0307-calling-something-that-is-not-a-function"),
    ("E0308", "e0308-wrong-types-in--"),
    ("E0309", "e0309-a-struct-with-missing-or-repeated-fields"),
    ("E0310", "e0310-a-result-or-an-option-that-nobody-looks-at"),
    (
        "E0311",
        "e0311--on-an-option-in-a-function-with-a-result-or-the-other-way-round",
    ),
    ("E0312", "e0312-a-field-and-a-function-with-the-same-name"),
    ("E0313", "e0313-printing-a-function"),
    ("E0314", "e0314-comparing-functions"),
    ("E0315", "e0315-a-for-over-something-else"),
    ("E0316", "e0316---on-something-without-items"),
    ("E0317", "e0317-a-map-key-of-the-wrong-type"),
    ("E0318", "e0318-an-endless-type"),
    ("E0319", "e0319-a-method-on-the-wrong-kind-of-values"),
    ("E0320", "e0320--where-it-cant-work"),
    ("E0321", "e0321--with-another-error-type"),
    ("E0322", "e0322-the-same-key-twice-in-a-map"),
    ("E0323", "e0323-for-key-value-over-something-else"),
    ("E0324", "e0324-a-mapentry-made-or-changed-by-hand"),
    ("E0401", "e0401-a-match-that-doesnt-cover-everything"),
    ("E0402", "e0402-a-pattern-of-the-wrong-type"),
    ("E0403", "e0403-wrong-number-of-values-in-a-pattern"),
    ("E0404", "e0404-names-in-a-pattern-that-dont-fit-together"),
    ("W0001", "w0001-a-value-that-nobody-uses"),
    ("W0002", "w0002-a-variable-that-is-never-used"),
    ("W0003", "w0003-a-var-that-never-changes"),
    ("W0004", "w0004-code-that-can-never-run"),
    ("W0005", "w0005-an-arm-that-can-never-run"),
];

#[cfg(test)]
mod tests {
    use super::ANCHORS;

    /// The link that GitHub makes for a heading: small letters, a `-` for
    /// each space, and nothing for other signs.
    fn anchor(heading: &str) -> String {
        let kept = heading.chars().filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => Some(c.to_ascii_lowercase()),
            _ => None,
        });
        kept.collect()
    }

    #[test]
    fn the_anchors_are_those_of_the_errors_page() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let page = std::fs::read_to_string(format!("{root}/docs/ERRORS.md"))
            .expect("the page can be read");
        let headings = page.lines().filter_map(|line| line.strip_prefix("### "));
        let found: Vec<(String, String)> = headings
            .filter_map(|heading| {
                let (code, _) = heading.split_once(": ")?;
                let is_code = code.len() == 5 && code.starts_with(['E', 'W']);
                is_code.then(|| (code.to_string(), anchor(heading)))
            })
            .collect();
        assert!(found.len() > 80, "the page has an entry for each code");
        if std::env::var_os("UPDATE_DOCS").is_some() {
            let path = format!("{root}/crates/lsp/src/codes.rs");
            let file = std::fs::read_to_string(&path).expect("this file can be read");
            let (head, rest) = file.split_once("&[(&str, &str)] = &[").expect("the table");
            let (_, tail) = rest.split_once("];").expect("the end of the table");
            let rows: Vec<String> = (found.iter())
                .map(|(code, anchor)| format!("    ({code:?}, {anchor:?}),\n"))
                .collect();
            let file = format!("{head}&[(&str, &str)] = &[\n{}];{tail}", rows.concat());
            std::fs::write(&path, file).expect("this file can be written");
            return;
        }
        let known: Vec<(String, String)> = (ANCHORS.iter())
            .map(|(code, anchor)| (code.to_string(), anchor.to_string()))
            .collect();
        assert!(found == known, "run this test again with UPDATE_DOCS=1");
    }

    /// Every code that a stage can report has a link.
    #[test]
    fn every_code_has_an_anchor() {
        let codes = (nawia_syntax::LEXER_CODES.iter())
            .chain(nawia_syntax::PARSER_CODES)
            .chain(nawia_types::CHECKER_CODES);
        for code in codes {
            assert!(ANCHORS.iter().any(|(known, _)| known == code), "{code}");
        }
    }
}
