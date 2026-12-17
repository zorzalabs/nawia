//! The `nawia` command.

use std::process::ExitCode;

const HELP: &str = "\
Nawia. Where your bugs go to die.

Usage: nawia [OPTION]

Options:
  -h, --help     Show this help
  -V, --version  Show the version

Nawia is at an early stage. Running and checking programs comes next.
";

/// The exit code for wrong usage, the same as for programs with compile errors.
const USAGE_ERROR: u8 = 2;

fn main() -> ExitCode {
    let first = std::env::args_os().nth(1);
    match first.as_ref().map(|arg| arg.to_string_lossy()).as_deref() {
        None | Some("-h" | "--help") => print!("{HELP}"),
        Some("-V" | "--version") => println!("nawia {}", env!("CARGO_PKG_VERSION")),
        Some(other) => {
            eprintln!(
                "error: nawia doesn't know `{other}`\n\nhelp: run `nawia --help` to see what it can do"
            );
            return ExitCode::from(USAGE_ERROR);
        }
    }
    ExitCode::SUCCESS
}
