//! Quick fixes from the `help:` lines, and formatting.

use serde_json::{Value, json};

use crate::editor::{Editor, URI, text_at};

/// Applies edits of the protocol to a text with `\n` line ends.
fn apply(text: &str, edits: &Value) -> String {
    let offset = |position: &Value| {
        let range = json!({ "start": { "line": 0, "character": 0 }, "end": position });
        text_at(text, &range).len()
    };
    let mut edits: Vec<&Value> = edits.as_array().expect("a list of edits").iter().collect();
    edits.sort_by_key(|edit| std::cmp::Reverse(offset(&edit["range"]["start"])));
    let mut text = text.to_string();
    for edit in edits {
        let (start, end) = (
            offset(&edit["range"]["start"]),
            offset(&edit["range"]["end"]),
        );
        text.replace_range(start..end, edit["newText"].as_str().expect("new text"));
    }
    text
}

/// The fixes that the editor is offered for one of the messages of a file.
fn fixes(editor: &mut Editor, diagnostic: &Value) -> Vec<Value> {
    let params = json!({
        "textDocument": { "uri": URI },
        "range": diagnostic["range"],
        "context": { "diagnostics": [diagnostic] },
    });
    match editor.request("textDocument/codeAction", params) {
        Value::Array(actions) => actions,
        other => panic!("{other}"),
    }
}

#[test]
fn a_fix_for_a_misspelled_method() {
    let text = "fn main() {\n  let scores = [12, 7, 30]\n  print(scores.lenght())\n}\n";
    let mut editor = Editor::new();
    let diagnostics = editor.open(text);
    let actions = fixes(&mut editor, &diagnostics[0]);
    assert_eq!(actions.len(), 1);
    let action = &actions[0];
    assert_eq!(action["title"], "Change to `length`");
    assert_eq!(action["kind"], "quickfix");
    assert_eq!(action["isPreferred"], true);
    assert_eq!(
        action["diagnostics"],
        json!([diagnostics[0]]),
        "the editor's own message"
    );
    let fixed = apply(text, &action["edit"]["changes"][URI]);
    assert_eq!(fixed, text.replace("lenght", "length"));
    // After the fix, nothing is wrong and nothing is offered.
    let diagnostics = editor.change(json!([{ "text": fixed }]));
    assert_eq!(diagnostics, [] as [Value; 0]);
}

/// Every message of a program, with every fix. Each fix is applied to see
/// what it does.
#[test]
fn every_suggestion_with_an_edit_is_a_fix() {
    let text = "struct Point { x: Float, y: Float }\n\
                fn half(n: Int) -> Float {\n  n.to_float() / 2.0;\n}\n\
                fn main() {\n  \
                  let p = Point { x: 1.0, z: 2.0 }\n  \
                  let name = 'Weles'\n  \
                  let count = lenght(name)\n  \
                  let n = \"12\".to_int()\n  \
                  if (count > 3) {\n    println(half(count))\n  }\n  \
                  let all: Array<Int> = [1].push(2)\n\
                }\n";
    let mut editor = Editor::new();
    let diagnostics = editor.open(text);
    let mut out = String::new();
    for diagnostic in diagnostics
        .iter()
        .filter(|diagnostic| diagnostic["severity"] != 4)
    {
        let title = diagnostic["message"]
            .as_str()
            .unwrap()
            .lines()
            .next()
            .unwrap();
        out += &format!("{}: {title}\n", diagnostic["code"].as_str().unwrap());
        let actions = fixes(&mut editor, diagnostic);
        let has_help_with_edit = !actions.is_empty();
        for action in &actions {
            let fixed = apply(text, &action["edit"]["changes"][URI]);
            let changed: Vec<String> = (fixed.lines().zip(text.lines()))
                .filter(|(new, old)| new != old)
                .map(|(new, _)| new.trim().to_string())
                .collect();
            out += &format!(
                "  fix: {}\n       {}\n",
                action["title"].as_str().unwrap(),
                changed.join(" ⏎ ")
            );
        }
        if !has_help_with_edit {
            out += "  no fix\n";
        }
    }
    insta::assert_snapshot!(out);
}

#[test]
fn one_fix_for_a_habit_in_the_whole_file() {
    let text = "fn main() {\n  let a = 1;\n  let b = 2;\n  print(a + b);\n}\n";
    let mut editor = Editor::new();
    let diagnostics = editor.open(text);
    // The fix is offered at the first semicolon and at each other one.
    for diagnostic in &diagnostics {
        let actions = fixes(&mut editor, diagnostic);
        assert_eq!(actions.len(), 1, "{diagnostic}");
        let fixed = apply(text, &actions[0]["edit"]["changes"][URI]);
        assert_eq!(fixed, text.replace(';', ""));
        assert_eq!(
            actions[0]["diagnostics"][0]["severity"], 1,
            "it belongs to the error"
        );
    }
    assert_eq!(diagnostics.len(), 3);
}

#[test]
fn fixes_only_where_the_cursor_is() {
    let text = "fn main() {\n  let a = [1];\n  print(a.lenght())\n}\n";
    let mut editor = Editor::new();
    editor.open(text);
    let at = |line: u64, from: u64, to: u64| {
        json!({
            "textDocument": { "uri": URI },
            "range": {
                "start": { "line": line, "character": from },
                "end": { "line": line, "character": to },
            },
            "context": { "diagnostics": [] },
        })
    };
    let titles = |editor: &mut Editor, params: Value| -> Vec<String> {
        let actions = editor.request("textDocument/codeAction", params);
        let actions = actions.as_array().expect("a list").clone();
        actions
            .iter()
            .map(|action| action["title"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(titles(&mut editor, at(0, 0, 5)), [] as [&str; 0]);
    assert_eq!(
        titles(&mut editor, at(1, 13, 13)).len(),
        1,
        "at the semicolon"
    );
    assert_eq!(titles(&mut editor, at(2, 12, 12)), ["Change to `length`"]);
    assert_eq!(titles(&mut editor, at(1, 0, 99)).len(), 1);
    assert_eq!(
        titles(&mut editor, at(2, 3, 5)),
        [] as [&str; 0],
        "on `print`"
    );
}

fn format(editor: &mut Editor) -> Value {
    let params = json!({
        "textDocument": { "uri": URI },
        "options": { "tabSize": 4, "insertSpaces": false },
    });
    editor.request("textDocument/formatting", params)
}

#[test]
fn formatting_gives_the_layout_of_nawia_fmt() {
    let text = "fn main(){\n    let name   = \"🐢\"\n  print( name )\n\n\n  print(1)\n}\n";
    let mut editor = Editor::new();
    editor.open(text);
    let edits = format(&mut editor);
    let formatted = apply(text, &edits);
    assert_eq!(Ok(formatted.clone()), nawia_syntax::format(text));
    assert_eq!(
        formatted,
        "fn main() {\n  let name = \"🐢\"\n  print(name)\n\n  print(1)\n}\n"
    );
    // Lines that stay are not touched: the last two are fine already.
    let edits = edits.as_array().expect("a list");
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0]["range"]["end"],
        json!({ "line": 3, "character": 0 })
    );
    // Once it is tidy, there is nothing to do.
    editor.change(json!([{ "text": formatted }]));
    assert_eq!(format(&mut editor), json!([]));
}

#[test]
fn every_example_keeps_its_layout() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut count = 0;
    for entry in std::fs::read_dir(folder).expect("the examples are there") {
        let path = entry.expect("a file").path();
        if path.extension().is_some_and(|extension| extension == "nwa") {
            let text = std::fs::read_to_string(&path).expect("it can be read");
            let text = text.replace("\r\n", "\n");
            let mut editor = Editor::new();
            assert_eq!(editor.open(&text), [] as [Value; 0], "{path:?}");
            assert_eq!(format(&mut editor), json!([]), "{path:?}");
            // And comes back to it from a messy one.
            // Twice the indent, and the same again for empty lines.
            let messy_line = |line: &str| {
                let indent = line.len() - line.trim_start_matches(' ').len();
                format!(
                    "{}{line}\n{}",
                    " ".repeat(indent),
                    if line.is_empty() { "\n" } else { "" }
                )
            };
            let messy: String = text.lines().map(messy_line).collect();
            editor.change(json!([{ "text": messy }]));
            assert_eq!(apply(&messy, &format(&mut editor)), text, "{path:?}");
            count += 1;
        }
    }
    assert!(count >= 6);
}

/// A formatter that guesses could lose code, so a broken file stays as it
/// is. The messages say what is wrong.
#[test]
fn a_file_with_a_syntax_mistake_is_not_formatted() {
    let mut editor = Editor::new();
    assert!(!editor.open("fn main( {\n    print(1)\n").is_empty());
    assert_eq!(format(&mut editor), Value::Null);
}

#[test]
fn formatting_changes_only_the_lines_in_the_middle() {
    for (text, start, end) in [
        ("fn main() {\n  print( 1 )\n}\n", 1, 1),
        ("fn  main() {\n  print(1)\n}\n", 0, 0),
        ("fn main() {\n  print(1)\n }\n", 2, 2),
        ("fn main() {\n  print(1)\n}", 2, 2),
        ("fn main() {\n  print(1)\n}\n\n\n", 3, 5),
        ("fn main() {\n  print(1)\n\n\n\n  print(1)\n}\n", 3, 5),
    ] {
        let mut editor = Editor::new();
        editor.open(text);
        let edits = format(&mut editor);
        assert_eq!(
            Ok(apply(text, &edits)),
            nawia_syntax::format(text),
            "{text:?}"
        );
        let range = &edits[0]["range"];
        assert_eq!(range["start"]["line"], start, "{text:?}: {edits}");
        assert_eq!(range["end"]["line"], end, "{text:?}: {edits}");
    }
}
