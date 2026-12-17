//! Standard output, for programs and for the REPL.

use std::io::{self, BufWriter, ErrorKind, IsTerminal, Stdout, Write};
use std::ops::ControlFlow;
use std::process::ExitCode;

use nawia_interp::Host;

use crate::{MAX_DEPTH, fail};

pub struct Output {
    out: BufWriter<Stdout>,
    /// Somebody who watches wants to see each line at once. A file doesn't, and
    /// writing it in big pieces is much faster.
    is_watched: bool,
    error: Option<io::Error>,
}

impl Output {
    pub fn new() -> Self {
        let stdout = io::stdout();
        Output {
            is_watched: stdout.is_terminal(),
            out: BufWriter::new(stdout),
            error: None,
        }
    }

    /// Writes text as it is. After an error, nothing is written any more.
    pub fn write(&mut self, text: &str) {
        if self.error.is_some() {
            return;
        }
        let mut result = self.out.write_all(text.as_bytes());
        if self.is_watched && result.is_ok() {
            result = self.out.flush();
        }
        self.error = result.err();
    }

    pub fn is_broken(&self) -> bool {
        self.error.is_some()
    }

    pub fn is_watched(&self) -> bool {
        self.is_watched
    }

    /// Writes what is still waiting. If not everything could be written, the
    /// result is the exit code.
    pub fn finish(mut self) -> Option<ExitCode> {
        let flushed = self.out.flush().err();
        let error = self.error.take().or(flushed)?;
        Some(match error.kind() {
            // Nobody wants to read the rest, as with `| head`.
            ErrorKind::BrokenPipe => ExitCode::SUCCESS,
            _ => fail(&format!("can't write the output: {error}")),
        })
    }
}

impl Host for Output {
    fn print(&mut self, line: &str) -> ControlFlow<()> {
        self.write(line);
        self.write("\n");
        match self.is_broken() {
            true => ControlFlow::Break(()),
            false => ControlFlow::Continue(()),
        }
    }

    fn max_depth(&self) -> usize {
        MAX_DEPTH
    }
}
