//! Functions as values.

use std::cell::RefCell;
use std::rc::Rc;

use nawia_diagnostics::Span;
use nawia_types::{LocalId, tree};

use crate::machine::{Machine, Run, Slot, returned};
use crate::value::{Closure, Function, Shared, Value};

impl Machine<'_> {
    /// Makes a closure out of its code.
    pub fn closure(&mut self, code: &Rc<tree::Closure>) -> Value {
        let captures = (code.captures.iter())
            .map(|&local| (local, self.share(local)))
            .collect();
        Value::function(Function::Closure(Closure {
            code: Rc::clone(code),
            frame_size: self.slots.len() - self.base,
            captures,
        }))
    }

    /// Moves a variable to a place that a closure can share. From now on, both
    /// see each other's changes.
    fn share(&mut self, local: LocalId) -> Shared {
        let slot = &mut self.slots[self.base + local.0];
        match slot {
            Slot::Shared(place) => Rc::clone(place),
            Slot::Own(value) => {
                let value = std::mem::replace(value, Value::Unit);
                let place = Rc::new(RefCell::new(value));
                *slot = Slot::Shared(Rc::clone(&place));
                place
            }
        }
    }

    /// Calls a function that is a value. `span` is the call.
    pub fn call_value(&mut self, function: &Value, args: Vec<Value>, span: Span) -> Run<Value> {
        let Value::Function(function) = function else {
            unreachable!("the checker allows only calls of functions");
        };
        match &**function {
            Function::Named(id) => self.call_function(*id, args, span),
            Function::BuiltIn(function) => self.call_built_in(*function, args, span),
            Function::Variant(owner, index) => Ok(Value::variant(*owner, *index as usize, args)),
            Function::Closure(closure) => {
                let outer = self.enter(closure.frame_size, span)?;
                let base = self.base;
                for (local, place) in &closure.captures {
                    self.slots[base + local.0] = Slot::Shared(Rc::clone(place));
                }
                for (param, arg) in closure.code.params.iter().zip(args) {
                    self.declare(*param, arg);
                }
                let result = self.block(&closure.code.body);
                self.leave(outer);
                returned(result)
            }
        }
    }
}
