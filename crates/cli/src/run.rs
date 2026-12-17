//! `nawia run FILE`

use std::ffi::OsString;
use std::io::{self, BufWriter, ErrorKind, IsTerminal, Stdout, Write};
use std::ops::ControlFlow;
use std::process::ExitCode;

use nawia_interp::{Ending, Host};

use crate::{FAILURE, MAX_DEPTH, check_file, fail, show};

/// The exit codes are in the specification, §9.
const FAILED: u8 = 1;
const PANIC: u8 = 101;

/// Writes the output of a program to standard output.
struct Output {
    out: BufWriter<Stdout>,
    /// Somebody who watches wants to see each line at once. A file doesn't, and
    /// writing it in big pieces is much faster.
    is_watched: bool,
    error: Option<io::Error>,
}

impl Output {
    fn write(&mut self, line: &str) -> io::Result<()> {
        self.out.write_all(line.as_bytes())?;
        self.out.write_all(b"\n")?;
        match self.is_watched {
            true => self.out.flush(),
            false => Ok(()),
        }
    }
}

impl Host for Output {
    fn print(&mut self, line: &str) -> ControlFlow<()> {
        match self.write(line) {
            Ok(()) => ControlFlow::Continue(()),
            Err(error) => {
                self.error = Some(error);
                ControlFlow::Break(())
            }
        }
    }

    fn max_depth(&self) -> usize {
        MAX_DEPTH
    }
}

pub fn run(path: &OsString) -> ExitCode {
    let (file, checked) = match check_file(path) {
        Ok(checked) => checked,
        Err(message) => return fail(&message),
    };
    show(&file, &checked.diagnostics);
    let Some(program) = checked.program else {
        return ExitCode::from(FAILURE);
    };
    if !checked.diagnostics.is_empty() {
        // Between the warnings and the output.
        eprintln!();
    }

    let stdout = io::stdout();
    let mut output = Output {
        is_watched: stdout.is_terminal(),
        out: BufWriter::new(stdout),
        error: None,
    };
    let ending = nawia_interp::run(program, &mut output).ending;
    // All output comes before a message about the ending.
    let flushed = output.out.flush().err();
    if let Some(error) = output.error.or(flushed) {
        return match error.kind() {
            // Nobody wants to read the rest, as with `| head`.
            ErrorKind::BrokenPipe => ExitCode::SUCCESS,
            _ => fail(&format!("can't write the output: {error}")),
        };
    }
    match ending {
        Ending::Done | Ending::Closed => ExitCode::SUCCESS,
        Ending::Failed(error) => {
            eprintln!("error: {error}");
            ExitCode::from(FAILED)
        }
        Ending::Panic(panic) => {
            show(&file, &[*panic]);
            ExitCode::from(PANIC)
        }
    }
}
