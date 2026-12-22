//! The language server: what an editor needs to feel at home in Nawia.
//!
//! An editor sends messages of the Language Server Protocol, and gets
//! messages back: what is wrong with a file, the type under the pointer,
//! where a name is declared, what can be written after a dot.
//!
//! The server is a plain function from messages to messages. It reads no
//! files and starts nothing: the editor sends the text of each open file.
//! Reading the messages from standard input is the job of `nawia lsp`, so
//! this crate also runs in a browser, and its tests need no process.
//!
//! After each change the whole file is checked again. Programs are single
//! files, so that takes less time than a key press.

mod actions;
mod codes;
mod complete;
mod diagnostics;
mod hover;
mod symbols;
mod text;

use std::collections::HashMap;

use nawia_syntax::Parsed;
use nawia_types::Options;
use nawia_types::notes::Analysis;
use serde_json::{Value, json};

use text::Text;

// The error codes of JSON-RPC and of the protocol.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const NOT_INITIALIZED: i64 = -32002;
const INTERNAL_ERROR: i64 = -32603;

/// A file that is open in the editor.
pub(crate) struct Document {
    text: Text,
    /// The number that the editor gave this version of the text.
    version: Value,
    parsed: Parsed,
    analysis: Analysis,
}

impl Document {
    fn new(text: String, version: Value) -> Self {
        let parsed = nawia_syntax::parse(&text);
        let analysis = nawia_types::analyze(&text, &parsed, Options::default());
        Document {
            text: Text::new(text),
            version,
            parsed,
            analysis,
        }
    }

    fn source(&self) -> &str {
        self.text.as_str()
    }
}

/// How far the conversation with the editor is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    /// Nothing but `initialize` is allowed yet.
    Fresh,
    Running,
    /// The editor asked to shut down. Only `exit` is allowed now.
    ShutDown,
    /// The editor said `exit`. The process should end with this code.
    Exited(u8),
}

/// A language server. It keeps the files that are open in the editor.
pub struct Server {
    state: State,
    documents: HashMap<String, Document>,
    /// Whether the editor can fill in a completion with the cursor at a
    /// chosen place, as in `push(|)`.
    snippets: bool,
}

impl Default for Server {
    fn default() -> Self {
        Server::new()
    }
}

impl Server {
    /// A server that waits for `initialize`.
    pub fn new() -> Self {
        Server {
            state: State::Fresh,
            documents: HashMap::new(),
            snippets: false,
        }
    }

    /// After the editor said `exit`: the code that the process should end
    /// with. It is 0 if the editor asked to shut down first, as it should.
    pub fn exit_code(&self) -> Option<u8> {
        match self.state {
            State::Exited(code) => Some(code),
            _ => None,
        }
    }

    /// Takes one message from the editor, as JSON, and gives back the
    /// messages to send. Works for every input, however broken.
    pub fn handle(&mut self, message: &str) -> Vec<String> {
        let Ok(message) = serde_json::from_str::<Value>(message) else {
            let error = error(Value::Null, PARSE_ERROR, "this message is not JSON");
            return vec![error.to_string()];
        };
        let mut out = Vec::new();
        // The compiler should never panic, whatever the code looks like.
        // If it has a bug after all, the editor must not lose its server
        // in the middle of a file: this one message fails, and the next
        // key press gets its answer again.
        let work = std::panic::AssertUnwindSafe(|| self.dispatch(&message, &mut out));
        if std::panic::catch_unwind(work).is_err() {
            out.clear();
            let id = message.get("id").filter(|id| !id.is_null());
            if let (Some(id), true) = (id, message["method"].is_string()) {
                let words = "Nawia hit a bug of its own. Please report it, with the code \
                             that caused it: https://github.com/zorzalabs/nawia/issues";
                out.push(error(id.clone(), INTERNAL_ERROR, words));
            }
        }
        out.iter().map(Value::to_string).collect()
    }

    fn dispatch(&mut self, message: &Value, out: &mut Vec<Value>) {
        let Some(method) = message["method"].as_str() else {
            // An answer to something we asked. We never ask, so there is
            // nothing to do with it. Anything else is not a message.
            if message.get("result").is_none() && message.get("error").is_none() {
                let id = message.get("id").cloned().unwrap_or(Value::Null);
                out.push(error(id, INVALID_REQUEST, "this message has no method"));
            }
            return;
        };
        let params = &message["params"];
        // A request has an id and wants an answer. A notification has none.
        let Some(id) = message.get("id").filter(|id| !id.is_null()).cloned() else {
            return self.notification(method, params, out);
        };
        let answer = match (self.state, method) {
            (State::Fresh, "initialize") => {
                self.state = State::Running;
                Ok(self.initialize(params))
            }
            (State::Fresh, _) => Err((NOT_INITIALIZED, "the server waits for `initialize`")),
            (State::Running, "shutdown") => {
                self.state = State::ShutDown;
                Ok(Value::Null)
            }
            (State::Running, _) => self.request(method, params),
            (State::ShutDown | State::Exited(_), _) => {
                Err((INVALID_REQUEST, "the server is shut down"))
            }
        };
        out.push(match answer {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err((code, message)) => error(id, code, message),
        });
    }

    fn initialize(&mut self, params: &Value) -> Value {
        let item = &params["capabilities"]["textDocument"]["completion"]["completionItem"];
        self.snippets = item["snippetSupport"].as_bool().unwrap_or(false);
        json!({
            "capabilities": {
                "positionEncoding": "utf-16",
                // The editor sends each change, not the whole text again.
                "textDocumentSync": { "openClose": true, "change": 2 },
                "hoverProvider": true,
                "definitionProvider": true,
                "completionProvider": { "triggerCharacters": ["."] },
                "codeActionProvider": { "codeActionKinds": ["quickfix"] },
                "documentFormattingProvider": true,
                "documentSymbolProvider": true,
            },
            "serverInfo": { "name": "nawia", "version": env!("CARGO_PKG_VERSION") },
        })
    }

    fn request(&mut self, method: &str, params: &Value) -> Result<Value, (i64, &'static str)> {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        // A file that the editor never opened: there is nothing to say.
        let document = self.documents.get(uri);
        let at = |document: &Document| document.text.offset_of(&params["position"]);
        Ok(match (method, document) {
            ("textDocument/hover", Some(document)) => hover::hover(document, at(document)),
            ("textDocument/definition", Some(document)) => {
                hover::definition(uri, document, at(document))
            }
            ("textDocument/completion", Some(document)) => {
                let items = complete::complete(document, at(document), self.snippets);
                json!({ "isIncomplete": false, "items": items })
            }
            ("textDocument/codeAction", Some(document)) => actions::quick_fixes(
                uri,
                document,
                &params["range"],
                &params["context"]["diagnostics"],
            ),
            ("textDocument/formatting", Some(document)) => actions::format(document),
            ("textDocument/documentSymbol", Some(document)) => symbols::symbols(document),
            (
                "textDocument/hover"
                | "textDocument/definition"
                | "textDocument/completion"
                | "textDocument/codeAction"
                | "textDocument/formatting"
                | "textDocument/documentSymbol",
                None,
            ) => Value::Null,
            _ => return Err((METHOD_NOT_FOUND, "the server doesn't know this request")),
        })
    }

    fn notification(&mut self, method: &str, params: &Value, out: &mut Vec<Value>) {
        if method == "exit" {
            self.state = State::Exited(match self.state {
                State::ShutDown => 0,
                _ => 1,
            });
            return;
        }
        if self.state != State::Running {
            return;
        }
        let document = &params["textDocument"];
        let Some(uri) = document["uri"].as_str() else {
            return;
        };
        match method {
            "textDocument/didOpen" => {
                let text = document["text"].as_str().unwrap_or("").to_string();
                self.set(uri, text, document["version"].clone(), out);
            }
            "textDocument/didChange" => {
                let Some(open) = self.documents.get(uri) else {
                    return;
                };
                let mut text = open.text.clone();
                for change in params["contentChanges"].as_array().into_iter().flatten() {
                    let new = change["text"].as_str().unwrap_or("");
                    match change.get("range").filter(|range| !range.is_null()) {
                        Some(range) => text.change(range, new),
                        // Without a range, it is the whole text.
                        None => text = Text::new(new.to_string()),
                    }
                }
                let text = text.as_str().to_string();
                self.set(uri, text, document["version"].clone(), out);
            }
            "textDocument/didClose" => {
                self.documents.remove(uri);
                // The editor keeps showing the last messages until told
                // that there are none.
                out.push(notification(
                    "textDocument/publishDiagnostics",
                    json!({ "uri": uri, "diagnostics": [] }),
                ));
            }
            // Other notifications, such as a cancelled request, need no
            // answer. Every request is answered at once anyway.
            _ => {}
        }
    }

    /// Takes the new text of a file, checks it, and tells the editor what
    /// is wrong with it.
    fn set(&mut self, uri: &str, text: String, version: Value, out: &mut Vec<Value>) {
        let document = Document::new(text, version);
        out.push(notification(
            "textDocument/publishDiagnostics",
            diagnostics::publish(uri, &document),
        ));
        self.documents.insert(uri.to_string(), document);
    }
}

fn notification(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
