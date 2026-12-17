//! `nawia debug`: looks inside the compiler. Its output may change any time.

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use nawia_diagnostics::{Diagnostic, SourceFile};
use nawia_syntax::{Lexed, dump, lex, parse};

use crate::{FAILURE, fail, read_source, show};

const USAGE: &str = "write `nawia debug tokens FILE` or `nawia debug ast FILE`";

pub fn run(args: &[OsString]) -> ExitCode {
    let [what, path] = args else {
        return fail(USAGE);
    };
    let look: fn(&SourceFile) -> (String, Vec<Diagnostic>) = match what.to_str() {
        Some("tokens") => |file| {
            let lexed = lex(file.text());
            (tokens(file, &lexed), lexed.diagnostics)
        },
        Some("ast") => |file| {
            let parsed = parse(file.text());
            (dump(&parsed.program), parsed.diagnostics)
        },
        _ => return fail(USAGE),
    };
    let file = match read_source(path) {
        Ok(file) => file,
        Err(message) => return fail(&message),
    };
    let (text, diagnostics) = look(&file);
    // Nobody reads the rest if the output was closed, as with `| head`.
    let _ = std::io::stdout().write_all(text.as_bytes());
    show(&file, &diagnostics);
    match diagnostics.is_empty() {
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
