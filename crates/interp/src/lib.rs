//! A tree walking interpreter. It defines how Nawia programs behave.
//!
//! It follows the specification as directly as possible, and prefers simple
//! code over fast code. The program comes from the type checker, so it makes
//! sense: there is no check here whether both sides of a `+` are numbers.

mod closures;
mod interactive;
mod machine;
mod map;
mod methods;
mod operators;
pub mod panics;
mod patterns;
mod places;
mod text;
mod value;

use std::ops::ControlFlow;
use std::rc::Rc;

use nawia_diagnostics::Diagnostic;
use nawia_types::tree::Program;

pub use interactive::{Interactive, Reply};
use machine::{Machine, Stop};
use value::{Owner, Value};

/// What a program needs from the world around it. The interpreter itself never
/// touches files or the terminal, so that it also works in a browser.
pub trait Host {
    /// Writes one line of output. `line` comes without the newline. With
    /// [`ControlFlow::Break`] the program stops, for example because nobody
    /// reads its output any more.
    fn print(&mut self, line: &str) -> ControlFlow<()>;

    /// How deep the interpreter may nest its own calls. If a program goes
    /// deeper, it stops with a panic. Each level needs up to
    /// [`STACK_PER_LEVEL`] bytes of the call stack.
    fn max_depth(&self) -> usize;
}

/// How much of the call stack one level of [`Host::max_depth`] can need.
/// Without optimizations, Rust uses far more. A test measures it.
pub const STACK_PER_LEVEL: usize = if cfg!(debug_assertions) { 8192 } else { 1536 };

/// How a program ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Ending {
    /// `main` came to its end.
    Done,
    /// `main` returned an `Err`. This is its value as text.
    Failed(String),
    /// The program had to stop.
    Panic(Box<Diagnostic>),
    /// The host wanted no more output.
    Closed,
}

/// What is known after a program has run.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    /// How it ended.
    pub ending: Ending,
    /// How many items of arrays, structs and the like were copied, because one
    /// side of a shared value changed. The tests check that no copy is made
    /// without a reason.
    pub copied: u64,
}

/// Runs a program from the start of `main` to its end.
pub fn run(program: Program, host: &mut dyn Host) -> Finished {
    let main = program.main;
    let mut machine = Machine::new(Rc::new(program), host);
    let ending = match run_main(&mut machine, main) {
        Ok(None) => Ending::Done,
        Ok(Some(error)) => Ending::Failed(error),
        Err(stop) => ending(stop),
    };
    Finished {
        ending,
        copied: machine.copied,
    }
}

/// Runs `main`, and gives back its error as text, if it returns one.
fn run_main(
    machine: &mut Machine,
    main: Option<nawia_types::FunctionId>,
) -> Result<Option<String>, Stop> {
    machine.work_out_constants()?;
    // The checker reports a missing `main`.
    let Some(main) = main else {
        return Ok(None);
    };
    let span = machine.program().functions[main.0].span;
    match machine.call_function(main, Vec::new(), span)? {
        Value::Variant(Owner::Result, 1, error) => machine.text(&error[0], span).map(Some),
        _ => Ok(None),
    }
}

fn ending(stop: Stop) -> Ending {
    match stop {
        Stop::Panic(panic) => Ending::Panic(panic),
        Stop::Closed => Ending::Closed,
        Stop::Return(_) | Stop::Break | Stop::Continue => {
            unreachable!("functions and loops deal with these")
        }
    }
}
