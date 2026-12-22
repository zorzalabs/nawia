//! `nawia lsp`: the real process, with real messages on its standard input.
//! What the messages mean is tested in `nawia-lsp`. Here it is about getting
//! them in and out.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Server {
    process: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Server {
    fn start() -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_nawia"))
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the nawia binary should start");
        Server {
            input: process.stdin.take(),
            output: BufReader::new(process.stdout.take().expect("its output")),
            process,
        }
    }

    /// Sends bytes as they are.
    fn write(&mut self, bytes: &[u8]) {
        let input = self.input.as_mut().expect("the input is open");
        input.write_all(bytes).expect("the server reads");
        input.flush().expect("the server reads");
    }

    /// Sends a message with its header.
    fn send(&mut self, message: &str) {
        self.write(format!("Content-Length: {}\r\n\r\n{message}", message.len()).as_bytes());
    }

    /// Reads one message of the server.
    fn read(&mut self) -> String {
        let mut length = None;
        loop {
            let mut line = String::new();
            self.output.read_line(&mut line).expect("the server writes");
            assert!(
                line.ends_with("\r\n"),
                "a header line ends with \\r\\n: {line:?}"
            );
            match line.trim_end().split_once(": ") {
                Some(("Content-Length", value)) => length = value.parse::<usize>().ok(),
                Some(other) => panic!("{other:?}"),
                None => break,
            }
        }
        let mut bytes = vec![0; length.expect("a length")];
        self.output
            .read_exact(&mut bytes)
            .expect("the whole message");
        String::from_utf8(bytes).expect("UTF-8")
    }

    /// Closes the input and waits for the end. Gives back the exit code and
    /// what the server wrote to its errors.
    fn end(mut self) -> (Option<i32>, String) {
        drop(self.input.take());
        let output = self.process.wait_with_output().expect("the server ends");
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).to_string(),
        )
    }
}

const HELLO: &str =
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;

#[test]
fn a_whole_conversation() {
    let mut server = Server::start();
    server.send(HELLO);
    let answer = server.read();
    assert!(
        answer.contains(r#""id":1"#) && answer.contains(r#""hoverProvider":true"#),
        "{answer}"
    );
    server.send(r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#);

    // An emoji is four bytes, and the length in the header counts bytes.
    let text = r#"fn main() {\n  let turtle = \"🐢\"\n  print(turtle.lenght())\n}\n"#;
    server.send(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///a.nwa","languageId":"nawia","version":1,"text":"{text}"}}}}}}"#
    ));
    let published = server.read();
    assert!(
        published.contains("textDocument/publishDiagnostics"),
        "{published}"
    );
    assert!(
        published.contains("String has no method called `lenght`"),
        "{published}"
    );
    assert!(
        published.contains("help: did you mean `length`?"),
        "{published}"
    );

    // Two messages in one write, as a fast editor sends them.
    let hover = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///a.nwa"},"position":{"line":1,"character":8}}}"#;
    let shutdown = r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#;
    let both = format!(
        "Content-Length: {}\r\n\r\n{hover}Content-Length: {}\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n{shutdown}",
        hover.len(),
        shutdown.len()
    );
    server.write(both.as_bytes());
    let answer = server.read();
    assert!(
        answer.contains(r#""id":2"#) && answer.contains("let turtle: String"),
        "{answer}"
    );
    let answer = server.read();
    assert!(
        answer.contains(r#""id":3"#) && answer.contains(r#""result":null"#),
        "{answer}"
    );

    server.send(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    assert_eq!(server.end(), (Some(0), String::new()));
}

#[test]
fn an_editor_that_leaves_without_goodbye() {
    let mut server = Server::start();
    server.send(HELLO);
    server.read();
    assert_eq!(server.end(), (Some(1), String::new()));
    // In the middle of a message.
    let mut server = Server::start();
    server.write(b"Content-Length: 500\r\n\r\n{\"jsonrpc\"");
    assert_eq!(server.end(), (Some(1), String::new()));
    // Without the two steps of a goodbye.
    let mut server = Server::start();
    server.send(HELLO);
    server.read();
    server.send(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    assert_eq!(server.end(), (Some(1), String::new()));
}

#[test]
fn something_that_is_no_editor() {
    let mut server = Server::start();
    server.write(b"hello\n\n");
    let (code, errors) = server.end();
    assert_eq!(code, Some(2));
    assert_eq!(
        errors,
        "error: a message came without its length\n\n\
         help: `nawia lsp` is for editors, which speak the Language Server Protocol\n"
    );
}

#[test]
fn a_message_that_is_not_json_gets_an_answer() {
    let mut server = Server::start();
    server.send("{ not json");
    let answer = server.read();
    assert!(answer.contains("-32700"), "{answer}");
    // And the server goes on.
    server.send(HELLO);
    assert!(server.read().contains(r#""id":1"#));
    assert_eq!(server.end().0, Some(1));
}

#[test]
fn the_command_takes_nothing_after_it() {
    let output = Command::new(env!("CARGO_BIN_EXE_nawia"))
        .args(["lsp", "main.nwa"])
        .output()
        .expect("the nawia binary should start");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "error: `lsp` takes nothing after it\n\n\
         help: an editor starts `nawia lsp` and talks to it. There is nothing to type here\n"
    );
}
