//! Snapshots of rendered messages. The codes and texts are made up, so that
//! the layout can be tested before the compiler has real errors to show.

use insta::assert_snapshot;
use nawia_diagnostics::{Color, Diagnostic, Edit, SourceFile, Span, render};
use proptest::prelude::*;

/// The span of the `n`th time `needle` appears, counted from 0.
fn nth(file: &SourceFile, needle: &str, n: usize) -> Span {
    let (start, _) = file.text().match_indices(needle).nth(n).expect(needle);
    Span::new(start, start + needle.len())
}

fn find(file: &SourceFile, needle: &str) -> Span {
    nth(file, needle, 0)
}

fn show(file: &SourceFile, diagnostic: &Diagnostic) -> String {
    render(file, diagnostic, Color::Off)
}

fn typo() -> (SourceFile, Diagnostic) {
    let file = SourceFile::new(
        "scores.nwa",
        "fn main() {\n  let scores = [12, 7, 30]\n  let n = scores.lenght()\n}\n",
    );
    let method = find(&file, "lenght");
    let error = Diagnostic::error(
        "E0304",
        "Array<Int> has no method called `lenght`",
        method,
        "not a method of Array<Int>",
    )
    .with_context(find(&file, "scores"))
    .with_fix("did you mean `length`?", vec![Edit::new(method, "length")]);
    (file, error)
}

/// The example from `docs/DESIGN.md` §3, letter for letter.
#[test]
fn design_example() {
    let (file, error) = typo();
    let design = include_str!("../../../docs/DESIGN.md");
    assert!(
        design.contains(&show(&file, &error)),
        "{}",
        show(&file, &error)
    );
}

/// The example from `docs/SPEC.md` §9, letter for letter.
#[test]
fn spec_panic() {
    let file = SourceFile::new(
        "bank.nwa",
        format!("{}  let total = balance + deposit\n", "\n".repeat(11)),
    );
    let panic = Diagnostic::panic(
        "this addition is too big for an Int",
        find(&file, "balance + deposit"),
        "9223372036854775807 + 1",
    )
    .with_explanation("An Int holds whole numbers up to 9223372036854775807.");
    let spec = include_str!("../../../docs/SPEC.md");
    assert!(
        spec.contains(&show(&file, &panic)),
        "{}",
        show(&file, &panic)
    );
}

/// The example from `docs/SPEC.md` §6, letter for letter.
#[test]
fn spec_example() {
    let file = SourceFile::new(
        "shapes.nwa",
        format!("{}  print(plot.area(2.0))\n}}\n", "\n".repeat(8)),
    );
    let error = Diagnostic::error(
        "E0312",
        "the field `area` can't be called, because it holds a Float",
        find(&file, "area"),
        "this is the field `area` of Plot",
    )
    .with_explanation(
        "There is also a function called `area`. After a dot, fields come before functions, \
         so the function was not used.",
    )
    .with_fix(
        "to call the function, write it in front",
        vec![Edit::new(find(&file, "plot.area(2.0)"), "area(plot, 2.0)")],
    );
    let spec = include_str!("../../../docs/SPEC.md");
    assert!(
        spec.contains(&show(&file, &error)),
        "{}",
        show(&file, &error)
    );
}

#[test]
fn colors() {
    let (file, error) = typo();
    let error = error.with_label(find(&file, "scores"), "this is an Array<Int>");
    let colored = render(&file, &error, Color::On);
    assert_snapshot!(colored.replace('\x1b', "<esc>"));
    // Colour must not change anything but the colour.
    let mut plain = String::new();
    for part in colored.split('\x1b') {
        plain.push_str(
            part.strip_prefix('[')
                .map_or(part, |p| p.split_once('m').unwrap().1),
        );
    }
    assert_eq!(plain, show(&file, &error));
}

#[test]
fn several_labels_on_one_line() {
    let file = SourceFile::new("a.nwa", "let total = price + name + count\n");
    let error = Diagnostic::error(
        "E0000",
        "these don't add up",
        find(&file, "name"),
        "a String",
    )
    .with_label(find(&file, "price"), "an Int")
    .with_label(find(&file, "count"), "an Int too");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn labels_that_overlap() {
    let file = SourceFile::new("a.nwa", "let total = price + name\n");
    let error = Diagnostic::error(
        "E0000",
        "these don't add up",
        find(&file, "name"),
        "a String",
    )
    .with_label(find(&file, "price + name"), "in this sum")
    .with_label(find(&file, "price"), "an Int");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn labels_far_apart() {
    let file = SourceFile::new(
        "a.nwa",
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n",
    );
    let error = Diagnostic::error("E0000", "too many numbers", find(&file, "ten"), "the last")
        .with_label(find(&file, "one"), "the first")
        .with_label(find(&file, "three"), "one line between is shown");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn span_over_a_few_lines() {
    let file = SourceFile::new("a.nwa", "let x = add(\n  1,\n\n  2)\n");
    let error = Diagnostic::error(
        "E0000",
        "bad call",
        find(&file, "add(\n  1,\n\n  2)"),
        "all of this",
    );
    assert_snapshot!(show(&file, &error));
}

#[test]
fn span_over_many_lines() {
    let file = SourceFile::new("a.nwa", "fn f() {\n  1\n  2\n  3\n  4\n}\n");
    let body = Span::new(7, file.text().len() - 1);
    let error = Diagnostic::warning("W0000", "long body", body, "this body");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn tabs_wide_characters_and_emoji() {
    let file = SourceFile::new("a.nwa", "\tlet x = \"日本 👩‍🚀 é\" + oops\n");
    let error = Diagnostic::error("E0000", "unknown name", find(&file, "oops"), "here")
        .with_label(find(&file, "👩‍🚀"), "an astronaut")
        .with_label(find(&file, "日本"), "Japan");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn control_and_hidden_characters_are_made_visible() {
    let file = SourceFile::new("a\x1b[31m.nwa", "let a = \x1b[31m\u{202e}b\r\n");
    let error = Diagnostic::error("E0000", "bad \x07 title", find(&file, "b"), "here");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn end_of_file() {
    let file = SourceFile::new("a.nwa", "fn main() {\n  print(1)\n\n");
    let end = Span::at(file.text().len());
    let error = Diagnostic::error("E0000", "missing `}`", end, "the file ends here")
        .with_label(find(&file, "{"), "opened here");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn empty_file() {
    let file = SourceFile::new("a.nwa", "");
    let error = Diagnostic::error("E0000", "nothing to run", Span::at(0), "an empty file");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn fix_that_inserts_deletes_and_adds_lines() {
    let file = SourceFile::new("a.nwa", "let a = 1; let b = f(2\nlet c = 3;\n");
    let edits = vec![
        Edit::new(nth(&file, ";", 1), ""),
        Edit::new(nth(&file, "; ", 0), "\n"),
        Edit::new(Span::at(file.text().find('2').unwrap() + 1), ")"),
    ];
    let error =
        Diagnostic::error("E0000", "messy", nth(&file, ";", 0), "").with_fix("tidy up", edits);
    assert_snapshot!(show(&file, &error));
}

#[test]
fn long_fix_is_cut_short() {
    let file = SourceFile::new("a.nwa", "a;\nb;\nc;\nd;\ne;\n");
    let edits = (0..5).map(|n| Edit::new(nth(&file, ";", n), "!")).collect();
    let error =
        Diagnostic::error("E0000", "messy", find(&file, ";"), "").with_fix("tidy up", edits);
    assert_snapshot!(show(&file, &error));
}

#[test]
fn the_same_mistake_many_times() {
    let file = SourceFile::new("a.nwa", "a; b;\nc;\nd;\ne;\n");
    let mut error = Diagnostic::error("E0000", "messy", find(&file, ";"), "not needed");
    for n in 1..5 {
        error = error.with_label(nth(&file, ";", n), "not needed");
    }
    assert_snapshot!(show(&file, &error));
}

proptest! {
    /// Spans that make no sense must still give a message and not a crash.
    #[test]
    fn never_panics(
        text in "([a-z żó👩‍🚀\t\r\n]|\\PC){0,40}",
        spans in prop::collection::vec((0usize..90, 0usize..90), 4),
    ) {
        let file = SourceFile::new("a.nwa", text);
        let span = |i: usize| {
            let (a, b) = spans[i];
            Span::new(a.min(b), a.max(b))
        };
        let error = Diagnostic::error("E0000", "title", span(0), "main")
            .with_label(span(1), "other")
            .with_context(span(2))
            .with_fix("fix", vec![Edit::new(span(3), "new\ntext")]);
        prop_assert!(show(&file, &error).ends_with('\n'));
        render(&file, &error, Color::On);
    }
}

/// On a phone, the words wrap sooner, and the code stays as it is.
#[test]
fn narrow_for_a_phone() {
    let (file, error) = typo();
    let error = error
        .with_explanation("Methods belong to a type. This one has no method with this name.")
        .with_help("if you meant the number of items, write `length`, which every array has");
    assert_snapshot!(nawia_diagnostics::render_narrow(
        &file,
        &error,
        Color::Off,
        40
    ));
}

/// A line with `count` numbers in an array, as a program might write it.
fn wide_line(count: usize) -> String {
    let numbers: Vec<String> = (1..=count).map(|n| n.to_string()).collect();
    format!("let numbers = [{}]\n", numbers.join(", "))
}

#[test]
fn a_wide_line_is_cut_around_the_mark() {
    let file = SourceFile::new("a.nwa", wide_line(80).replace(" 40,", " 4O,"));
    let wrong = find(&file, "4O");
    let error = Diagnostic::error("E0000", "not a number", wrong, "this has a letter in it")
        .with_fix("write a zero", vec![Edit::new(wrong, "40")]);
    assert_snapshot!(show(&file, &error));
}

#[test]
fn a_wide_line_with_the_mark_at_its_start_or_end() {
    let file = SourceFile::new("a.nwa", wide_line(80));
    let start = Diagnostic::error("E0000", "at the start", find(&file, "numbers"), "here");
    let last = Diagnostic::error("E0000", "at the end", find(&file, "80"), "here");
    let behind = Span::at(file.text().len() - 1);
    let behind = Diagnostic::error("E0000", "behind the end", behind, "here");
    let shown = [start, last, behind].map(|error| show(&file, &error));
    assert_snapshot!(shown.join("\n----------\n\n"));
}

#[test]
fn a_wide_line_with_marks_far_apart() {
    let file = SourceFile::new("a.nwa", wide_line(80));
    let error = Diagnostic::error("E0000", "two places", find(&file, "60"), "the main one")
        .with_label(find(&file, "numbers"), "far to the left")
        .with_label(find(&file, "58"), "close by")
        .with_label(find(&file, "79"), "far to the right");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn a_mark_wider_than_the_screen() {
    let file = SourceFile::new("a.nwa", wide_line(80));
    let start = file.text().find('[').unwrap();
    let array = Span::new(start, file.text().len() - 1);
    let error = Diagnostic::error("E0000", "a long array", array, "all of this");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn a_wide_line_with_wide_characters() {
    let text = format!("let text = \"{}\" + 1\n", "日本語のテキスト、".repeat(12));
    let file = SourceFile::new("a.nwa", text);
    let error = Diagnostic::error("E0000", "not text", find(&file, "1"), "a number");
    assert_snapshot!(show(&file, &error));
}

#[test]
fn lines_around_a_wide_one_stay_whole() {
    let text = format!("let first = 1\n{}let last = frist\n", wide_line(80));
    let file = SourceFile::new("a.nwa", text);
    let error = Diagnostic::error("E0000", "a typo", find(&file, "frist"), "not a known name")
        .with_label(find(&file, "first"), "this one is close");
    assert_snapshot!(show(&file, &error));
}

proptest! {
    /// However wide a line is and wherever the marks are, the message stays
    /// narrow, and every mark stays below the code.
    #[test]
    fn wide_lines_stay_narrow(
        text in "([a-z żó👩‍🚀日\t]|\\PC){0,300}",
        spans in prop::collection::vec((0usize..700, 0usize..700), 3),
    ) {
        let file = SourceFile::new("a.nwa", text);
        let span = |i: usize| {
            let (a, b) = spans[i];
            Span::new(a.min(b), a.max(b))
        };
        let error = Diagnostic::error("E0000", "title", span(0), "main")
            .with_label(span(1), "other")
            .with_fix("fix", vec![Edit::new(span(2), "new")]);
        let shown = show(&file, &error);
        for line in shown.lines().filter(|line| line.contains(" | ")) {
            let width = unicode_width::UnicodeWidthStr::width(line);
            prop_assert!(width <= 130, "{width} columns: {line}");
        }
        render(&file, &error, Color::On);
    }
}

/// Both lines of the fix are shown, also if the second one has no indent.
#[test]
fn fix_that_splits_a_line() {
    let file = SourceFile::new("repl", "f() g()\n");
    let second = find(&file, "g()");
    let error = Diagnostic::error("E0102", "two statements on one line", second, "").with_fix(
        "put it on its own line",
        vec![Edit::new(Span::new(3, 4), "\n")],
    );
    let text = show(&file, &error);
    assert!(text.ends_with("\n  1 | f()\n  2 | g()\n"), "{text}");
}
