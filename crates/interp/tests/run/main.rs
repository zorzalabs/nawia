//! Runs programs and checks what they do.

/// Puts statements into `main`.
macro_rules! body {
    ($code:expr) => {
        &format!("fn main() {{\n{}\n}}\n", $code)
    };
}

mod closures;
mod control;
mod copies;
mod data;
mod docs;
mod library_cases;
mod methods;
mod numbers;
mod panics;
mod stack;
mod text;

use std::ops::ControlFlow;

use nawia_diagnostics::{Color, SourceFile, render};
use nawia_interp::{Ending, Host, STACK_PER_LEVEL, run};
use nawia_syntax::parse;
use nawia_types::{Options, check};

/// Enough for tests that nest calls deeply.
const STACK: usize = 256 << 20;

/// Collects the output.
struct Recorder(String);

impl Host for Recorder {
    fn print(&mut self, line: &str) -> ControlFlow<()> {
        self.0.push_str(line);
        self.0.push('\n');
        ControlFlow::Continue(())
    }

    fn max_depth(&self) -> usize {
        STACK / 2 / STACK_PER_LEVEL
    }
}

/// What a program did.
struct Ran {
    output: String,
    ending: Ending,
    copied: u64,
}

fn run_source(source: &str) -> Ran {
    let source = source.to_string();
    let ran = std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let file = SourceFile::new("test.nwa", source.as_str());
            let checked = check(&source, &parse(&source), Options::default());
            let program = checked.program.unwrap_or_else(|| {
                let messages = checked.diagnostics.iter();
                let messages: Vec<_> = messages.map(|d| render(&file, d, Color::Off)).collect();
                panic!("{}", messages.join("\n"))
            });
            let mut host = Recorder(String::new());
            let finished = run(program, &mut host);
            Ran {
                output: host.0,
                ending: finished.ending,
                copied: finished.copied,
            }
        });
    let ran = ran.expect("a thread").join();
    ran.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// The output of a program that comes to its end.
fn output(source: &str) -> String {
    let ran = run_source(source);
    assert_eq!(ran.ending, Ending::Done, "{source}");
    ran.output
}

/// Checks that each piece of code gives this value as text.
fn gives(cases: &[(&str, &str)]) {
    let mut wrong = Vec::new();
    for (code, wanted) in cases {
        let found = output(body!(format!("print({code})")));
        if found != format!("{wanted}\n") {
            wrong.push(format!("{code}\n  gives  {found}  wanted {wanted}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The message of a program that has to stop.
fn message(source: &str) -> String {
    match run_source(source).ending {
        Ending::Panic(panic) => {
            let file = SourceFile::new("test.nwa", source);
            render(&file, &panic, Color::Off)
        }
        ending => panic!("{ending:?} in {source}"),
    }
}

/// The messages of some programs, for a snapshot.
fn messages(sources: &[&str]) -> String {
    let messages: Vec<String> = sources.iter().map(|source| message(source)).collect();
    messages.join("\n----------\n\n")
}
