//! What is wrong with a file, as the editor gets it.

use serde_json::json;

use crate::editor::{Editor, show};

const SCORES: &str =
    "fn main() {\n  let scores = [12, 7, 30]\n  let n = scores.lenght()\n  print(n)\n}\n";

#[test]
fn open_shows_the_whole_message() {
    let mut editor = Editor::new();
    let diagnostics = editor.open(SCORES);
    insta::assert_snapshot!(show(SCORES, &diagnostics));
}

#[test]
fn other_places_are_links_and_hints() {
    let text = "fn half(n: Int) -> Int {\n  n / 2.0\n}\n\nfn main() {\n  let total = half(\"ten\")\n  print(total);\n  print(1);\n}\n";
    let mut editor = Editor::new();
    let diagnostics = editor.open(text);
    insta::assert_snapshot!(show(text, &diagnostics));
}

#[test]
fn warnings_and_code_that_does_nothing() {
    let text =
        "fn main() {\n  let unused = 1\n  var same = 2\n  print(same)\n  return\n  print(3)\n}\n";
    let mut editor = Editor::new();
    let diagnostics = editor.open(text);
    insta::assert_snapshot!(show(text, &diagnostics));
}

/// Columns are counted in UTF-16: `ż` is one unit, an emoji is two.
#[test]
fn emoji_in_the_line() {
    let text = "fn main() {\n  let żółw = \"🐢💀\" + nic + \"🐢\"\n}\n";
    let mut editor = Editor::new();
    let diagnostics = editor.open(text);
    insta::assert_snapshot!(show(text, &diagnostics));
    let unknown = diagnostics
        .iter()
        .find(|diagnostic| diagnostic["code"] == "E0201")
        .expect("`nic` is not known");
    // `  let żółw = "🐢💀" + ` is 14 characters before the emoji, 4 units
    // of emoji, and 5 more.
    assert_eq!(
        unknown["range"]["start"],
        json!({ "line": 1, "character": 22 })
    );
    assert_eq!(
        unknown["range"]["end"],
        json!({ "line": 1, "character": 25 })
    );
}

#[test]
fn a_change_gives_new_messages() {
    let mut editor = Editor::new();
    assert_eq!(editor.open(SCORES).len(), 1);
    // Only the wrong name is replaced: line 2, characters 17 to 23.
    let range = json!({
        "start": { "line": 2, "character": 17 },
        "end": { "line": 2, "character": 23 },
    });
    let diagnostics = editor.change(json!([{ "range": range, "text": "length" }]));
    assert_eq!(diagnostics, [] as [serde_json::Value; 0]);
    // Two changes in one message: each one counts from the text after
    // the one before it.
    let at = |line: u64, character: u64| json!({ "line": line, "character": character });
    let diagnostics = editor.change(json!([
        { "range": { "start": at(1, 2), "end": at(1, 5) }, "text": "💀" },
        { "range": { "start": at(1, 4), "end": at(1, 5) }, "text": "let " },
    ]));
    // The line is now `  💀let scores = [12, 7, 30]`: the second change
    // put `let ` in the place of the space behind the emoji, which is two
    // units wide.
    assert_eq!(diagnostics[0]["code"], "E0008");
    assert_eq!(
        diagnostics[0]["range"],
        json!({ "start": at(1, 2), "end": at(1, 4) })
    );
    let range = json!({ "start": at(1, 2), "end": at(1, 4) });
    let diagnostics = editor.change(json!([{ "range": range, "text": "" }]));
    assert_eq!(
        diagnostics,
        [] as [serde_json::Value; 0],
        "without the emoji it is fine again"
    );
    // A change without a range is a whole new text.
    let diagnostics = editor.change(json!([{ "text": "fn main() { print(nothing) }\n" }]));
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["code"], "E0201");
}

#[test]
fn closing_takes_the_messages_away() {
    let mut editor = Editor::new();
    assert_eq!(editor.open(SCORES).len(), 1);
    assert_eq!(editor.close(), [] as [serde_json::Value; 0]);
    assert_eq!(
        editor.at("hover", &json!({ "line": 1, "character": 7 })),
        serde_json::Value::Null
    );
}

#[test]
fn broken_code_gives_messages_and_no_crash() {
    let text = "fn main( {\n  let x = \"never ends\n  if x {\n  print(x.\n";
    let mut editor = Editor::new();
    let diagnostics = editor.open(text);
    insta::assert_snapshot!(show(text, &diagnostics));
}

/// A place where something is missing has no text to underline. The mark
/// goes to the character next to it.
#[test]
fn an_empty_place_is_made_visible() {
    for text in [
        "fn main() {\n  print(1\n}\n",
        "fn main() {\n  let x = \n}\n",
        "fn f(",
    ] {
        let mut editor = Editor::new();
        let diagnostics = editor.open(text);
        assert!(!diagnostics.is_empty(), "{text}");
        for diagnostic in &diagnostics {
            let range = &diagnostic["range"];
            assert_ne!(range["start"], range["end"], "{text}: {diagnostic}");
        }
    }
    // Nothing is next to the mistake of an empty file.
    let mut editor = Editor::new();
    assert_eq!(editor.open("").len(), 1);
}

#[test]
fn many_other_places_are_cut_off() {
    let text = "fn main() {\n".to_string() + &"  print(1);\n".repeat(500) + "}\n";
    let mut editor = Editor::new();
    let diagnostics = editor.open(&text);
    assert_eq!(diagnostics.len(), 101, "the message and a hundred hints");
    assert_eq!(
        diagnostics[0]["relatedInformation"]
            .as_array()
            .map(Vec::len),
        Some(100)
    );
}
