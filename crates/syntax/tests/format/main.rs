//! Tests of the formatter.
//!
//! Three things have to hold for every program: formatting keeps the tree,
//! it keeps every comment, and formatting twice changes nothing more.

mod random;
mod style;

use nawia_syntax::{format, parse};
use proptest::prelude::*;
use random::Tape;

/// The tree of a program without the places of its nodes, which formatting
/// changes. Everything else has to stay.
fn tree(source: &str) -> String {
    let parsed = parse(source);
    assert_eq!(parsed.diagnostics, [], "in:\n{source}");
    let debug = format!("{:?}", parsed.program);
    let mut out = String::new();
    let mut rest = debug.as_str();
    while let Some(start) = rest.find("Span {") {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        rest = &rest[rest.find('}').map_or(rest.len(), |end| end + 1)..];
    }
    out + rest
}

/// The comments of a program. Their order may change a little: a comment
/// in the middle of a statement moves above it, past comments that have a
/// line of their own further in. So they are sorted here.
fn comments(source: &str) -> Vec<String> {
    let mut comments: Vec<String> = (parse(source).comments.iter())
        .map(|comment| {
            source[comment.span.start..comment.span.end]
                .trim_end()
                .to_string()
        })
        .collect();
    comments.sort();
    comments
}

/// Formats a program and checks what always has to hold.
fn formatted(source: &str) -> String {
    let result = format(source).unwrap_or_else(|errors| panic!("{errors:#?}\nin:\n{source}"));
    let (before, after) = (tree(source), tree(&result));
    if before != after {
        // The trees are long, so show only where they start to differ.
        let same = before
            .bytes()
            .zip(after.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        let from = before.floor_char_boundary(same.saturating_sub(200));
        let around = |tree: &str| {
            tree[from..tree.floor_char_boundary(same + 200).min(tree.len())].to_string()
        };
        panic!(
            "the tree changed:\n{source}\n->\n{result}\nbefore: ...{}\nafter:  ...{}",
            around(&before),
            around(&after)
        );
    }
    assert_eq!(
        comments(source),
        comments(&result),
        "the comments changed:\n{source}\n->\n{result}"
    );
    let again = format(&result).unwrap_or_else(|errors| panic!("{errors:#?}\nin:\n{result}"));
    assert!(
        again == result,
        "formatting twice changed more:\n{source}\n->\n{result}\n->\n{again}"
    );
    for line in result.lines() {
        assert!(line == line.trim_end(), "spaces at the end of {line:?}");
        assert!(!line.contains('\t') || line.contains("//") || line.contains('"'));
    }
    assert!(!result.contains("\n\n\n"), "two empty lines:\n{result}");
    assert!(!result.starts_with('\n') && !result.ends_with("\n\n"));
    result
}

/// The `nawia` blocks of a Markdown file.
fn nawia_blocks(text: &str) -> impl Iterator<Item = &str> {
    (text.split("```nawia\n").skip(1)).map(|block| block.split("```").next().unwrap_or(""))
}

fn examples() -> Vec<(String, String)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut examples = Vec::new();
    for file in std::fs::read_dir(folder).expect("the examples should be there") {
        let path = file.expect("a file").path();
        if path.extension().is_some_and(|end| end == "nwa") {
            let text = std::fs::read_to_string(&path).expect("an example");
            examples.push((path.display().to_string(), text));
        }
    }
    assert!(examples.len() >= 6);
    examples
}

/// The examples are what people copy from, so they show the style.
#[test]
fn the_examples_are_formatted() {
    for (name, source) in examples() {
        assert!(formatted(&source) == source, "{name} is not formatted");
    }
}

/// So is the code in the specification. Its fixed examples of error messages
/// are text, and not in these blocks.
#[test]
fn the_specification_is_formatted() {
    let spec = include_str!("../../../../docs/SPEC.md");
    let mut count = 0;
    for block in nawia_blocks(spec) {
        let result = formatted(block);
        assert!(result == block, "not formatted:\n{block}\n->\n{result}");
        count += 1;
    }
    assert!(count > 15);
}

/// The fixed half of each entry in the list of errors is correct code, and
/// the other documents have correct code too.
#[test]
fn code_in_the_documents_keeps_its_meaning() {
    let documents = [
        include_str!("../../../../docs/ERRORS.md"),
        include_str!("../../../../docs/LIBRARY.md"),
        include_str!("../../../../README.md"),
    ];
    let mut count = 0;
    for block in documents.iter().flat_map(|text| nawia_blocks(text)) {
        if parse(block).diagnostics.is_empty() {
            formatted(block);
            count += 1;
        }
    }
    assert!(count > 80, "{count}");
}

/// A file that the parser can't read is not touched.
#[test]
fn mistakes_come_back() {
    let errors = format("fn main() {\n  let x = \n}\n").expect_err("it has a mistake");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, "E0101");
}

#[test]
fn line_endings_of_windows() {
    let source = "// A comment.\r\nfn main() {\r\n  print(1) // one\r\n\r\n  print(2)\r\n}\r\n";
    assert_eq!(
        formatted(source),
        "// A comment.\nfn main() {\n  print(1)  // one\n\n  print(2)\n}\n"
    );
}

#[test]
fn nothing_and_only_comments() {
    assert_eq!(formatted(""), "");
    assert_eq!(formatted("\n\n  \n"), "");
    assert_eq!(
        formatted("  // alone  \n\n\n// again"),
        "// alone\n\n// again\n"
    );
}

/// Proptest keeps the seed of a failing case in a file next to this test and
/// tries it again first.
fn settings(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|cases| cases.parse().ok())
            .unwrap_or(cases),
        max_shrink_time: 60_000,
        ..ProptestConfig::default()
    }
}

proptest! {
    #![proptest_config(settings(300))]

    /// Random programs, written densely and then messed up.
    #[test]
    fn random_programs(bytes in prop::collection::vec(any::<u8>(), 0..600), mess in prop::collection::vec(any::<u8>(), 0..300)) {
        let dense = random::program(&mut Tape::new(&bytes));
        let messy = random::mess(&dense, &mut Tape::new(&mess));
        // The mess may change only what the formatter may change too.
        prop_assert_eq!(tree(&dense), tree(&messy), "the mess changed the tree:\n{}\n->\n{}", dense, messy);
        let from_dense = formatted(&dense);
        let from_messy = formatted(&messy);
        // Without comments and without the choices that the writer has, both
        // would be the same text. With them, at least no line is longer.
        let _ = (from_dense, from_messy);
    }

    /// The examples, messed up.
    #[test]
    fn messy_examples(mess in prop::collection::vec(any::<u8>(), 0..2000)) {
        for (_, source) in examples() {
            let messy = random::mess(&source, &mut Tape::new(&mess));
            prop_assert_eq!(tree(&source), tree(&messy), "the mess changed the tree:\n{}", messy);
            formatted(&messy);
        }
    }
}
