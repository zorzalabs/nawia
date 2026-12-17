//! Runs code that comes in pieces, as in a REPL.

use std::rc::Rc;

use nawia_types::tree::Program;
use nawia_types::{Code, Type};

use crate::machine::{Machine, Slot, Stop};
use crate::value::Value;
use crate::{Ending, Host, ending};

/// The values of an interactive session.
#[derive(Debug, Default)]
pub struct Interactive {
    slots: Vec<Slot>,
    constants: Vec<Value>,
}

/// What came out of an input.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// The code came to its end. If it has a value that is not `()`, this is
    /// its text. A String has quotes.
    Done(Option<String>),
    /// A `return`, or a `?` that found no value, gave back this value.
    Returned(String),
    /// The code had to stop. What it declared doesn't exist.
    Stopped(Ending),
}

impl Interactive {
    /// Runs the code of an input. `program` has all declarations up to this
    /// input.
    pub fn run(&mut self, program: &Program, code: &Code, host: &mut dyn Host) -> Reply {
        let mut machine = Machine::new(Rc::new(program.clone()), host);
        machine.slots = std::mem::take(&mut self.slots);
        machine.constants = std::mem::take(&mut self.constants);
        let empty = || Slot::Own(Value::Unit);
        machine.slots.resize_with(code.variable_count, empty);
        machine
            .constants
            .resize(program.constants.len(), Value::Unit);

        let span = code.block.span;
        let reply = match machine.block(&code.block) {
            Ok(value) => {
                for &(local, constant) in &code.constants {
                    machine.constants[constant.0] = machine.get(local);
                }
                match code.block.value {
                    Some(_) if code.block.ty != Type::Unit => {
                        machine.text_inside(&value, span).map(Some).map(Reply::Done)
                    }
                    _ => Ok(Reply::Done(None)),
                }
            }
            Err(Stop::Return(value)) => machine.text_inside(&value, span).map(Reply::Returned),
            Err(stop) => Err(stop),
        };
        self.slots = std::mem::take(&mut machine.slots);
        self.constants = std::mem::take(&mut machine.constants);
        reply.unwrap_or_else(|stop| Reply::Stopped(ending(stop)))
    }
}
