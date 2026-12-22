//! `nawia fmt FILE`

use std::ffi::OsString;
use std::io::{Read, Write};
use std::process::ExitCode;

use nawia_diagnostics::SourceFile;

use crate::{FAILURE, fail, read_source, show};

const USAGE: &str = "nawia fmt [--check] FILE...\n      nawia fmt -   (reads standard input)";

/// The exit code of `--check` for a file that is not formatted. Mistakes in
/// the code get the code for compile errors, so a script can tell them apart.
const NOT_FORMATTED: u8 = 1;

pub fn fmt(args: &[OsString]) -> ExitCode {
    let mut check = false;
    let mut paths = Vec::new();
    for arg in args {
        match arg.to_string_lossy().as_ref() {
            "--check" => check = true,
            "-" => paths.push(arg),
            option if option.starts_with('-') => {
                return fail(&format!("`fmt` doesn't know `{option}`\n\nhelp: {USAGE}"));
            }
            _ => paths.push(arg),
        }
    }
    if paths.is_empty() {
        return fail(&format!("`fmt` needs a file\n\nhelp: {USAGE}"));
    }
    let is_input = |path: &&OsString| path.to_string_lossy() == "-";
    if paths.iter().any(is_input) && paths.len() > 1 {
        return fail(&format!(
            "`-` stands for standard input, so it can't come with files\n\nhelp: {USAGE}"
        ));
    }

    // Every file gets its turn, also after one with a mistake. The worst
    // result decides how the command ends.
    let mut worst = 0;
    for path in paths {
        let result = match is_input(&path) {
            true => input(check),
            false => file(path, check),
        };
        worst = worst.max(result);
    }
    ExitCode::from(worst)
}

/// Formats one file where it is. Returns the exit code for it.
fn file(path: &OsString, check: bool) -> u8 {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(message) => {
            eprintln!("error: {message}");
            return FAILURE;
        }
    };
    let name = source.name();
    let Some(formatted) = format(&source, name) else {
        return FAILURE;
    };
    match (formatted == source.text(), check) {
        (true, true) => 0,
        (true, false) => {
            println!("{name} was already formatted");
            0
        }
        (false, true) => {
            eprintln!("{name} is not formatted\n\nhelp: run `nawia fmt {name}`");
            NOT_FORMATTED
        }
        (false, false) => match std::fs::write(path, formatted) {
            Ok(()) => {
                println!("formatted {name}");
                0
            }
            Err(error) => {
                eprintln!("error: can't write `{name}`: {error}");
                FAILURE
            }
        },
    }
}

/// Formats standard input and writes the result to standard output.
fn input(check: bool) -> u8 {
    let mut text = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut text) {
        eprintln!("error: can't read standard input: {error}");
        return FAILURE;
    }
    let source = SourceFile::new("<input>", text);
    let Some(formatted) = format(&source, "the input") else {
        return FAILURE;
    };
    match (check, formatted == source.text()) {
        (true, true) => 0,
        (true, false) => {
            eprintln!("the input is not formatted");
            NOT_FORMATTED
        }
        (false, _) => {
            // Nobody reads the rest if the output was closed.
            let _ = std::io::stdout().write_all(formatted.as_bytes());
            0
        }
    }
}

/// Formats a program, or shows why it can't be read. `what` is how the
/// program is called in the last line of that.
fn format(source: &SourceFile, what: &str) -> Option<String> {
    match nawia_syntax::format(source.text()) {
        Ok(formatted) => Some(formatted),
        Err(diagnostics) => {
            show(source, &diagnostics);
            eprintln!(
                "\n{what} was not formatted, because it has mistakes that have to be fixed first."
            );
            None
        }
    }
}
