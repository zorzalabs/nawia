//! `nawia debug`: looks inside the compiler. Its output may change any time.

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use nawia_diagnostics::SourceFile;
use nawia_syntax::{Lexed, lex};

use crate::{FAILURE, fail, read_source, show};

pub fn run(args: &[OsString]) -> ExitCode {
    let [what, path] = args else {
        return fail("write `nawia debug tokens FILE`");
    };
    if what != "tokens" {
        return fail("write `nawia debug tokens FILE`");
    }
    let file = match read_source(path) {
        Ok(file) => file,
        Err(message) => return fail(&message),
    };
    let lexed = lex(file.text());
    // Nobody reads the rest if the output was closed, as with `| head`.
    let _ = std::io::stdout().write_all(tokens(&file, &lexed).as_bytes());
    show(&file, &lexed.diagnostics);
    match lexed.diagnostics.is_empty() {
        true => ExitCode::SUCCESS,
        false => ExitCode::from(FAILURE),
    }
}

/// One line for each token: its position, its kind and its text. A `↵` marks
/// the tokens that come after a newline.
fn tokens(file: &SourceFile, lexed: &Lexed) -> String {
    let mut out = String::new();
    for token in &lexed.tokens {
        let start = file.position(token.span.start);
        let position = format!("{}:{}", start.line, start.column);
        let newline = if token.newline_before { '↵' } else { ' ' };
        let kind = format!("{:?}", token.kind);
        let line = format!(
            "{position:>8} {newline} {kind:<20} {}",
            file.slice(token.span)
        );
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}
