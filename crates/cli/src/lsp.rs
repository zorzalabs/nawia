//! `nawia lsp`: the language server, for editors.
//!
//! The editor starts this command and talks to it through standard input
//! and output. Each message is JSON with a small header in front that says
//! how many bytes it has:
//!
//! ```text
//! Content-Length: 52\r\n
//! \r\n
//! {"jsonrpc":"2.0","method":"initialized","params":{}}
//! ```
//!
//! Everything that the messages mean is in `nawia-lsp`. This file only moves
//! them in and out.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use nawia_lsp::Server;

use crate::fail;

pub(crate) fn run(args: &[std::ffi::OsString]) -> ExitCode {
    if !args.is_empty() {
        return fail(
            "`lsp` takes nothing after it\n\n\
             help: an editor starts `nawia lsp` and talks to it. There is nothing to type here",
        );
    }
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let mut server = Server::new();
    loop {
        let message = match read_message(&mut input) {
            Ok(Some(message)) => message,
            // The editor is gone without a goodbye.
            Ok(None) => return ExitCode::from(1),
            Err(problem) => return fail(&problem),
        };
        for answer in server.handle(&message) {
            let sent = write!(output, "Content-Length: {}\r\n\r\n{answer}", answer.len())
                .and_then(|()| output.flush());
            if sent.is_err() {
                // Nobody reads the answers any more.
                return ExitCode::from(1);
            }
        }
        if let Some(code) = server.exit_code() {
            return ExitCode::from(code);
        }
    }
}

/// Reads one message. `None` at the end of the input.
fn read_message(input: &mut impl BufRead) -> Result<Option<String>, String> {
    let mut length = None;
    loop {
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) => return Ok(None),
            Ok(_) => {}
            Err(error) => return Err(format!("can't read the editor's message: {error}")),
        }
        let line = line.trim_end_matches(['\r', '\n']);
        // An empty line ends the header.
        if line.is_empty() {
            break;
        }
        // Other header lines, such as the content type, say nothing new.
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let Some(length) = length else {
        return Err("a message came without its length\n\n\
                    help: `nawia lsp` is for editors, which speak the Language Server Protocol"
            .to_string());
    };
    let mut bytes = vec![0; length];
    match input.read_exact(&mut bytes) {
        Ok(()) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(_) => Ok(None),
    }
}
