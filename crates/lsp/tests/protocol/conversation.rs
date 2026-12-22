//! The rules of the conversation: hello, goodbye, and what happens to
//! messages that make no sense.

use serde_json::{Value, json};

use crate::editor::{Editor, URI};

#[test]
fn hello_says_what_the_server_can_do() {
    let mut editor = Editor::silent();
    let result = editor.request("initialize", json!({ "capabilities": {} }));
    insta::assert_snapshot!(serde_json::to_string_pretty(&result["capabilities"]).unwrap());
    assert_eq!(result["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn nothing_works_before_hello() {
    let mut editor = Editor::silent();
    let position =
        json!({ "textDocument": { "uri": URI }, "position": { "line": 0, "character": 0 } });
    let answer = editor.ask("textDocument/hover", position);
    assert_eq!(answer["error"]["code"], -32002);
    // A notification gets no answer, and is not acted on.
    let document = json!({ "uri": URI, "languageId": "nawia", "version": 1, "text": "x" });
    assert!(
        editor
            .notify("textDocument/didOpen", json!({ "textDocument": document }))
            .is_empty()
    );
    assert_eq!(editor.server.exit_code(), None);
}

#[test]
fn goodbye_in_two_steps() {
    let mut editor = Editor::new();
    assert_eq!(editor.request("shutdown", Value::Null), Value::Null);
    assert_eq!(editor.server.exit_code(), None);
    let answer = editor.ask("textDocument/hover", json!({}));
    assert_eq!(
        answer["error"]["code"], -32600,
        "nothing is answered after `shutdown`"
    );
    assert!(editor.notify("exit", Value::Null).is_empty());
    assert_eq!(editor.server.exit_code(), Some(0));
}

#[test]
fn leaving_without_goodbye_is_a_failure() {
    let mut editor = Editor::new();
    editor.notify("exit", Value::Null);
    assert_eq!(editor.server.exit_code(), Some(1));
}

#[test]
fn broken_messages_get_an_error_and_no_crash() {
    let mut editor = Editor::new();
    let answers = editor.server.handle("{ this is not JSON");
    let answer: Value = serde_json::from_str(&answers[0]).unwrap();
    assert_eq!(answer["error"]["code"], -32700);
    assert_eq!(answer["id"], Value::Null);

    let answers = editor.send(json!({ "jsonrpc": "2.0", "id": 7 }));
    assert_eq!(answers[0]["error"]["code"], -32600);
    assert_eq!(answers[0]["id"], 7);

    let answer = editor.ask("textDocument/rename", json!({}));
    assert_eq!(answer["error"]["code"], -32601);
    // Notifications that the server doesn't know are fine.
    assert!(
        editor
            .notify("$/cancelRequest", json!({ "id": 1 }))
            .is_empty()
    );
    assert!(
        editor
            .notify("workspace/didChangeConfiguration", json!({}))
            .is_empty()
    );
    // An answer to a question that the server never asked.
    assert!(
        editor
            .send(json!({ "jsonrpc": "2.0", "id": 1, "result": null }))
            .is_empty()
    );

    // Messages with the wrong shape: every value in the wrong place.
    for params in [
        json!(null),
        json!(3),
        json!("text"),
        json!([1, 2]),
        json!({ "textDocument": 5 }),
    ] {
        for method in ["didOpen", "didChange", "didClose"] {
            editor.notify(&format!("textDocument/{method}"), params.clone());
        }
        for method in [
            "hover",
            "definition",
            "completion",
            "codeAction",
            "formatting",
            "documentSymbol",
        ] {
            let answer = editor.ask(&format!("textDocument/{method}"), params.clone());
            assert_eq!(answer["result"], Value::Null, "{method} {params}");
        }
    }
    // An id can be text.
    let request = json!({ "jsonrpc": "2.0", "id": "abc", "method": "shutdown" });
    assert_eq!(editor.send(request)[0]["id"], "abc");
}

#[test]
fn a_file_that_was_never_opened() {
    let mut editor = Editor::new();
    let position = json!({ "line": 0, "character": 0 });
    assert_eq!(editor.at("hover", &position), Value::Null);
    assert_eq!(editor.at("completion", &position), Value::Null);
    let document = json!({ "uri": URI, "version": 2 });
    let change = json!({ "textDocument": document, "contentChanges": [{ "text": "x" }] });
    assert!(editor.notify("textDocument/didChange", change).is_empty());
}
