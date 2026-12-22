//! The server while somebody types. Most of the time the code is half
//! done, and the server has to go on answering.

use serde_json::{Value, json};

use crate::editor::{Editor, position};

fn examples() -> Vec<(String, String)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut examples = Vec::new();
    for entry in std::fs::read_dir(folder).expect("the examples are there") {
        let path = entry.expect("a file").path();
        if path.extension().is_some_and(|extension| extension == "nwa") {
            let name = path
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .to_string();
            let text = std::fs::read_to_string(&path).expect("it can be read");
            examples.push((name, text.replace("\r\n", "\n")));
        }
    }
    examples.sort();
    assert!(examples.len() >= 6);
    examples
}

/// Asks for everything at a place, and checks that each answer comes.
fn ask_everything(editor: &mut Editor, text: &str, offset: usize) {
    let at = position(text, offset);
    for method in ["hover", "definition", "completion"] {
        editor.at(method, &at);
    }
    let document = json!({ "uri": crate::editor::URI });
    let range = json!({ "start": at, "end": at });
    editor.request(
        "textDocument/codeAction",
        json!({ "textDocument": document, "range": range, "context": { "diagnostics": [] } }),
    );
    editor.request(
        "textDocument/documentSymbol",
        json!({ "textDocument": document }),
    );
    editor.request(
        "textDocument/formatting",
        json!({ "textDocument": document, "options": {} }),
    );
}

/// Types an example from the first character to the last, as an editor
/// sends it: one change for each character. After each one the server
/// answers with messages, and with everything else when asked.
fn type_it(name: &str, text: &str, ask_every: usize) {
    let mut editor = Editor::new();
    assert_eq!(editor.open("").len(), 1, "an empty file has no `main`");
    let mut typed = String::new();
    let mut diagnostics = Vec::new();
    for (count, c) in text.chars().enumerate() {
        let at = position(&typed, typed.len());
        let change = json!([{ "range": { "start": at, "end": at }, "text": c.to_string() }]);
        diagnostics = editor.change(change);
        typed.push(c);
        // After a dot is where an editor asks on its own.
        if count % ask_every == 0 || c == '.' {
            ask_everything(&mut editor, &typed, typed.len());
        }
    }
    // The server's text is the same as the editor's: nothing is wrong
    // with the finished example.
    assert_eq!(diagnostics, [] as [Value; 0], "{name}");
}

#[test]
fn an_example_typed_one_character_at_a_time() {
    for (name, text) in examples() {
        // The long one takes a while, so it is asked less often.
        let ask_every = if text.len() > 3000 { 23 } else { 5 };
        type_it(&name, &text, ask_every);
    }
}

/// The same from the other end: the example loses its last character
/// again and again, as if somebody held the delete key.
#[test]
fn an_example_deleted_one_character_at_a_time() {
    for (name, text) in examples().into_iter().filter(|(_, text)| text.len() < 2000) {
        let mut editor = Editor::new();
        assert_eq!(editor.open(&text), [] as [Value; 0], "{name}");
        let mut left = text.clone();
        while let Some(c) = left.pop() {
            let start = position(&left, left.len());
            let mut end = start.clone();
            match c {
                '\n' => {
                    end = json!({ "line": start["line"].as_u64().unwrap() + 1, "character": 0 })
                }
                _ => {
                    let units = c.len_utf16() as u64;
                    end["character"] = json!(start["character"].as_u64().unwrap() + units);
                }
            }
            editor.change(json!([{ "range": { "start": start, "end": end }, "text": "" }]));
            if left.len() % 7 == 0 {
                ask_everything(&mut editor, &left, left.len());
            }
        }
        assert_eq!(
            editor.change(json!([{ "text": text }])),
            [] as [Value; 0],
            "{name}"
        );
    }
}

/// Every request at every place of a finished example, and of one that is
/// cut off in the middle.
#[test]
fn every_place_of_an_example() {
    let (_, text) = (examples().into_iter())
        .find(|(name, _)| name == "shapes.nwa")
        .expect("it is there");
    for text in [text.clone(), text[..text.len() / 2].to_string()] {
        let mut editor = Editor::new();
        editor.open(&text);
        for offset in (0..=text.len()).filter(|&offset| text.is_char_boundary(offset)) {
            let at = position(&text, offset);
            for method in ["hover", "definition", "completion"] {
                editor.at(method, &at);
            }
        }
    }
}

/// Places that don't exist: the protocol says how to read them, and the
/// server must not trip over them.
#[test]
fn places_outside_of_the_text() {
    let text = "fn main() {\n  let name = \"🐢\"\n  print(name)\n}\n";
    let mut editor = Editor::new();
    editor.open(text);
    for (line, character) in [
        (0, 999),
        (999, 0),
        (1, 14),
        (1, 13),
        (4, 0),
        (4, 1),
        (u32::MAX as u64, u32::MAX as u64),
    ] {
        let at = json!({ "line": line, "character": character });
        for method in ["hover", "definition", "completion"] {
            editor.at(method, &at);
        }
        // A change there is read as a change at the nearest real place.
        let mut editor = Editor::new();
        editor.open(text);
        editor.change(json!([{ "range": { "start": at, "end": at }, "text": "x" }]));
    }
    // The end before the start.
    let range = json!({
        "start": { "line": 2, "character": 5 },
        "end": { "line": 1, "character": 0 },
    });
    editor.change(json!([{ "range": range, "text": "x" }]));
    // Inside of the emoji, which is two units wide: 13 is its first half.
    let mut editor = Editor::new();
    editor.open(text);
    let inside = json!({ "line": 1, "character": 14 });
    let diagnostics =
        editor.change(json!([{ "range": { "start": inside, "end": inside }, "text": "!" }]));
    assert_eq!(
        diagnostics,
        [] as [Value; 0],
        "the `!` went before the emoji, into the text"
    );
}
