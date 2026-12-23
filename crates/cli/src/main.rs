//! The `nawia` command.

mod build;
mod debug;
mod fmt;
mod lsp;
mod output;
mod repl;
mod run;
mod wasm;

use std::ffi::OsString;
use std::io::IsTerminal;
use std::process::ExitCode;

use nawia_diagnostics::{Color, Diagnostic, SourceFile, render};
use nawia_types::{Checked, Options};

const HELP: &str = "\
Nawia. Where your bugs go to die.

Usage: nawia run [--wasm] FILE
       nawia build FILE [-o OUT]
       nawia repl
       nawia check FILE
       nawia fmt [--check] FILE...
       nawia lsp
       nawia [OPTION]

Commands:
  run FILE       Run a program. With --wasm, compile it to WebAssembly first
  build FILE     Compile a program to WebAssembly
  repl           Type code and see at once what it does
  check FILE     Look for mistakes in a program, without running it
  fmt FILE...    Tidy up the layout of programs. With --check, change
                 nothing and only say which files are not tidy
  lsp            Serve an editor: messages while you type, types on hover,
                 completions. Editors start this on their own

Options:
  -h, --help     Show this help
  -V, --version  Show the version

A tour of the language: https://zorzalabs.github.io/nawia/#tour
";

/// The exit code for wrong usage, the same as for programs with compile errors.
const FAILURE: u8 = 2;

/// How much memory the call stack may use. Nawia programs can nest their calls
/// deeply, and the main thread of a process often has only 1 to 8 MB. The
/// system gives out the memory only when it is needed.
const STACK_SIZE: usize = 256 << 20;

/// How deep the interpreter may go. The rest of the stack is for everything
/// around it.
const MAX_DEPTH: usize = (STACK_SIZE - (4 << 20)) / nawia_interp::STACK_PER_LEVEL;

fn main() -> ExitCode {
    let thread = std::thread::Builder::new().stack_size(STACK_SIZE);
    match thread.spawn(command) {
        Ok(thread) => match thread.join() {
            Ok(code) => code,
            Err(panic) => std::panic::resume_unwind(panic),
        },
        Err(error) => fail(&format!("can't start: {error}")),
    }
}

fn command() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let words: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
    let words: Vec<&str> = words.iter().map(|word| word.as_ref()).collect();
    match words[..] {
        [] | ["-h" | "--help", ..] => print!("{HELP}"),
        ["-V" | "--version", ..] => println!("nawia {}", env!("CARGO_PKG_VERSION")),
        ["run", "--wasm", _] => return wasm::run(&args[2]),
        ["run", file] if !file.starts_with('-') => return run::run(&args[1]),
        ["run", option, ..] if option.starts_with('-') && option != "--wasm" => {
            return fail(&format!(
                "`run` doesn't know `{option}`\n\nhelp: nawia run [--wasm] FILE"
            ));
        }
        ["run", ..] => return fail("`run` needs one file\n\nhelp: nawia run [--wasm] FILE"),
        ["build", ..] => return build::build(&args[1..]),
        ["repl"] => return repl::repl(),
        ["repl", ..] => {
            return fail("`repl` takes no file\n\nhelp: to run a file, write `nawia run FILE`");
        }
        ["check", _] => return check(&args[1]),
        ["check", ..] => return fail("`check` needs one file\n\nhelp: nawia check FILE"),
        ["fmt", ..] => return fmt::fmt(&args[1..]),
        ["lsp", ..] => return lsp::run(&args[1..]),
        // For working on the compiler, so the help doesn't mention it.
        ["debug", ..] => return debug::run(&args[1..]),
        [other, ..] => return unknown_command(other),
    }
    ExitCode::SUCCESS
}

/// The commands, for a guess at what a misspelled one should be.
const COMMANDS: [&str; 6] = ["run", "build", "repl", "check", "fmt", "lsp"];

/// Something that is neither a command nor an option.
fn unknown_command(word: &str) -> ExitCode {
    // `nawia hello.nwa` is what many other tools would understand.
    let is_file = word.ends_with(".nwa") || std::path::Path::new(word).is_file();
    // What other tools call their commands.
    let other_name = match word {
        "format" => Some("fmt"),
        "compile" => Some("build"),
        "lint" => Some("check"),
        "server" | "language-server" | "langserver" => Some("lsp"),
        _ => None,
    };
    let guess = other_name.or_else(|| nawia_diagnostics::similar(word, COMMANDS));
    let help = match guess {
        _ if is_file => format!("to run this file, write `nawia run {word}`"),
        Some(command) => format!("did you mean `nawia {command}`?"),
        None => "run `nawia --help` to see what it can do".to_string(),
    };
    fail(&format!(
        "nawia doesn't know the command `{word}`\n\nhelp: {help}"
    ))
}

/// `nawia check FILE`
fn check(path: &OsString) -> ExitCode {
    let (file, checked) = match check_file(path) {
        Ok(checked) => checked,
        Err(message) => return fail(&message),
    };
    show(&file, &checked.diagnostics);
    match checked.program {
        Some(_) => ExitCode::SUCCESS,
        None => ExitCode::from(FAILURE),
    }
}

/// Reads and checks a program.
fn check_file(path: &OsString) -> Result<(SourceFile, Checked), String> {
    let file = read_source(path)?;
    let parsed = nawia_syntax::parse(file.text());
    let checked = nawia_types::check(file.text(), &parsed, Options::default());
    Ok((file, checked))
}

/// Reports a problem that has nothing to do with a place in the source.
fn fail(message: &str) -> ExitCode {
    eprintln!("error: {message}");
    ExitCode::from(FAILURE)
}

/// Reads a source file, or says in plain words why that didn't work.
fn read_source(path: &OsString) -> Result<SourceFile, String> {
    use std::io::ErrorKind;
    let name = path.to_string_lossy();
    let bytes = std::fs::read(path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => format!("there is no file `{name}`"),
        ErrorKind::IsADirectory => format!("`{name}` is a folder and not a file"),
        ErrorKind::PermissionDenied => format!("no permission to read `{name}`"),
        _ => format!("can't read `{name}`: {error}"),
    })?;
    let text = String::from_utf8(bytes).map_err(|error| {
        let good = error.utf8_error().valid_up_to();
        let line = error.as_bytes()[..good]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
            + 1;
        format!(
            "`{name}` is not a UTF-8 text file. The first problem is on line {line}\n\n\
             help: if it is a text file, save it again with the encoding UTF-8"
        )
    })?;
    Ok(SourceFile::new(name, text))
}

/// Prints messages to standard error, with an empty line between them.
fn show(file: &SourceFile, diagnostics: &[Diagnostic]) {
    let color = color(std::io::stderr().is_terminal());
    eprint!("{}", messages(file, diagnostics, color));
}

fn messages(file: &SourceFile, diagnostics: &[Diagnostic], color: Color) -> String {
    let messages: Vec<String> = diagnostics.iter().map(|d| render(file, d, color)).collect();
    messages.join("\n")
}

/// Colours are for terminals, and only if the person there wants them.
fn color(is_terminal: bool) -> Color {
    // https://no-color.org: any value that isn't empty turns colours off.
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    match is_terminal && !no_color {
        true => Color::On,
        false => Color::Off,
    }
}
