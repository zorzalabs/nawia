//! A pretend editor: it sends what an editor sends, and keeps the answers.

use nawia_lsp::Server;
use serde_json::{Value, json};

/// The address of the one file in most tests.
pub const URI: &str = "file:///work/main.nwa";

pub struct Editor {
    pub server: Server,
    next_id: i64,
    version: i64,
}

/// A place in a text, as the protocol counts it.
pub fn position(text: &str, offset: usize) -> Value {
    let before = &text[..offset];
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    json!({
        "line": before.matches('\n').count(),
        "character": before[line_start..].encode_utf16().count(),
    })
}

/// Takes the `|` out of a text, and says where it was.
pub fn cursor(marked: &str) -> (String, Value) {
    let offset = marked.find('|').expect("the text has a `|` for the cursor");
    let text = marked.replacen('|', "", 1);
    let position = position(&text, offset);
    (text, position)
}

/// The text of a range in a file with lines that end in `\n`.
pub fn text_at<'a>(text: &'a str, range: &Value) -> &'a str {
    let offset = |position: &Value| {
        let line = position["line"].as_u64().expect("a line") as usize;
        let character = position["character"].as_u64().expect("a character") as usize;
        let start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
        let mut units = 0;
        for (at, c) in text[start..].char_indices() {
            if units >= character {
                return start + at;
            }
            units += c.len_utf16();
        }
        text.len()
    };
    &text[offset(&range["start"])..offset(&range["end"])]
}

impl Editor {
    /// An editor that has said hello, and can fill in calls with a cursor.
    pub fn new() -> Self {
        let mut editor = Editor::silent();
        let capabilities = json!({
            "textDocument": { "completion": { "completionItem": { "snippetSupport": true } } },
        });
        let answer = editor.request("initialize", json!({ "capabilities": capabilities }));
        assert_eq!(answer["serverInfo"]["name"], "nawia");
        assert!(editor.notify("initialized", json!({})).is_empty());
        editor
    }

    /// An editor that hasn't said anything yet.
    pub fn silent() -> Self {
        Editor {
            server: Server::new(),
            next_id: 0,
            version: 0,
        }
    }

    /// Sends a message, and gives back what the server sends.
    pub fn send(&mut self, message: Value) -> Vec<Value> {
        let answers = self.server.handle(&message.to_string());
        let read = |answer: &String| serde_json::from_str(answer).expect("the server writes JSON");
        answers.iter().map(read).collect()
    }

    /// Sends a request, and gives back the whole answer.
    pub fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let mut answers = self.send(request);
        assert_eq!(answers.len(), 1, "one answer to one request");
        let answer = answers.remove(0);
        assert_eq!(answer["id"], id);
        assert_eq!(answer["jsonrpc"], "2.0");
        answer
    }

    /// Sends a request that has to work, and gives back its result.
    pub fn request(&mut self, method: &str, params: Value) -> Value {
        let mut answer = self.ask(method, params);
        assert!(answer.get("error").is_none(), "{method}: {answer}");
        answer["result"].take()
    }

    pub fn notify(&mut self, method: &str, params: Value) -> Vec<Value> {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    /// Sends a notification about a file, and gives back the messages that
    /// the server publishes for it.
    fn published(&mut self, method: &str, params: Value) -> Vec<Value> {
        let mut answers = self.notify(method, params);
        assert_eq!(answers.len(), 1, "the messages are published once");
        let mut answer = answers.remove(0);
        assert_eq!(answer["method"], "textDocument/publishDiagnostics");
        assert!(answer.get("id").is_none());
        assert_eq!(answer["params"]["uri"], URI);
        if method != "textDocument/didClose" {
            assert_eq!(answer["params"]["version"], self.version);
        }
        match answer["params"]["diagnostics"].take() {
            Value::Array(diagnostics) => diagnostics,
            other => panic!("{other}"),
        }
    }

    /// Opens the file with this text.
    pub fn open(&mut self, text: &str) -> Vec<Value> {
        self.version = 1;
        let document = json!({ "uri": URI, "languageId": "nawia", "version": 1, "text": text });
        self.published("textDocument/didOpen", json!({ "textDocument": document }))
    }

    /// Changes the open file. A change without a range is a whole new text.
    pub fn change(&mut self, changes: Value) -> Vec<Value> {
        self.version += 1;
        let document = json!({ "uri": URI, "version": self.version });
        let params = json!({ "textDocument": document, "contentChanges": changes });
        self.published("textDocument/didChange", params)
    }

    pub fn close(&mut self) -> Vec<Value> {
        let document = json!({ "uri": URI });
        self.published("textDocument/didClose", json!({ "textDocument": document }))
    }

    /// A request about a place in the open file.
    pub fn at(&mut self, method: &str, position: &Value) -> Value {
        let params = json!({ "textDocument": { "uri": URI }, "position": position });
        self.request(&format!("textDocument/{method}"), params)
    }

    /// Opens a text, and asks about the place of its `|`.
    pub fn open_at(&mut self, method: &str, marked: &str) -> (String, Value) {
        let (text, position) = cursor(marked);
        self.open(&text);
        let answer = self.at(method, &position);
        (text, answer)
    }
}

/// The messages for a file, in a form that is easy to read: where each one
/// is, the text that is underlined, and what it says.
pub fn show(text: &str, diagnostics: &[Value]) -> String {
    let place = |range: &Value| {
        let (start, end) = (&range["start"], &range["end"]);
        format!(
            "{}:{}-{}:{}",
            start["line"], start["character"], end["line"], end["character"]
        )
    };
    let mut out = String::new();
    for diagnostic in diagnostics {
        let severity = match diagnostic["severity"].as_u64() {
            Some(1) => "error",
            Some(2) => "warning",
            Some(4) => "hint",
            other => panic!("{other:?}"),
        };
        let range = &diagnostic["range"];
        assert_eq!(diagnostic["source"], "nawia");
        out += &format!(
            "{severity}[{}] at {} `{}`\n",
            diagnostic["code"].as_str().expect("a code"),
            place(range),
            text_at(text, range)
        );
        if let Some(link) = diagnostic["codeDescription"]["href"].as_str() {
            out += &format!("  link: {link}\n");
        }
        if let Some(tags) = diagnostic.get("tags") {
            out += &format!("  tags: {tags}\n");
        }
        for line in diagnostic["message"].as_str().expect("a message").lines() {
            out += format!("  | {line}").trim_end();
            out += "\n";
        }
        for related in diagnostic["relatedInformation"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let range = &related["location"]["range"];
            assert_eq!(related["location"]["uri"], URI);
            out += &format!(
                "  see {} `{}`: {}\n",
                place(range),
                text_at(text, range),
                related["message"].as_str().expect("words")
            );
        }
    }
    out
}
