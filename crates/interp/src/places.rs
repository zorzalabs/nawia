//! Changing variables and parts of them, as in `grid[y][x] = true`.
//!
//! The change happens inside of the variable. Taking the value out, changing it
//! and putting it back would be simpler, but then two sides would hold it for a
//! moment, and all of it would be copied each time.

use nawia_diagnostics::{Diagnostic, Span};
use nawia_types::tree::{BinaryOp, Expr, Place, Step, StepKind};

use crate::machine::{Machine, Run, Slot};
use crate::map::{self, Key};
use crate::operators::operate;
use crate::panics::{self, Length};
use crate::text::key_text;
use crate::value::Value;

impl Machine<'_> {
    /// `place = value` and `place += value`. `span` is all of it.
    pub fn assign(
        &mut self,
        place: &Place,
        op: Option<BinaryOp>,
        value: &Expr,
        span: Span,
    ) -> Run<()> {
        let indexes = self.indexes(place)?;
        let value = match op {
            None => self.eval(value)?,
            Some(op) => {
                let before = self.read(place, &indexes)?;
                let value = self.eval(value)?;
                operate(op, &before, &value, span)?
            }
        };
        // `map[key] = value` adds the key if it is new. Anything else needs
        // the key to be there already.
        let adds = op.is_none();
        let copied = &mut self.copied;
        let value_place = match &mut self.slots[self.base + place.local.0] {
            Slot::Own(target) => {
                let part = part(target, &place.steps, &indexes, adds, copied)?;
                std::mem::replace(part, value)
            }
            Slot::Shared(shared) => {
                let target = &mut *shared.borrow_mut();
                let part = part(target, &place.steps, &indexes, adds, copied)?;
                std::mem::replace(part, value)
            }
        };
        // The old value is freed after the change, when nothing is borrowed.
        drop(value_place);
        Ok(())
    }

    /// Works out the positions and keys in the `[ ]` of a place.
    pub fn indexes(&mut self, place: &Place) -> Run<Vec<Value>> {
        let mut indexes = Vec::new();
        for step in &place.steps {
            if let StepKind::Index(index) | StepKind::Key(index) = &step.kind {
                indexes.push(self.eval(index)?);
            }
        }
        Ok(indexes)
    }

    /// The value of a place. Nothing is copied for this.
    fn read(&self, place: &Place, indexes: &[Value]) -> Run<Value> {
        let mut value = self.get(place.local);
        let mut indexes = indexes.iter();
        for step in &place.steps {
            value = match (&step.kind, &value) {
                (StepKind::Field(index), Value::Struct(_, fields)) => fields[*index].clone(),
                (StepKind::Index(_), Value::Array(items)) => {
                    let index = int(indexes.next());
                    let at = position(index, items.len()).ok_or_else(|| {
                        panics::no_item(index, &Length::of(items.len()), step.span)
                    })?;
                    items[at].clone()
                }
                (StepKind::Key(_), Value::Map(table)) => {
                    let key = key(indexes.next());
                    match table.get(&key) {
                        Some(value) => value.clone(),
                        None => return Err(missing_key(&key, step.span).into()),
                    }
                }
                _ => unreachable!("the checker knows which parts a value has"),
            };
        }
        Ok(value)
    }

    /// Finds the place and lets `change` work on the value there. The number
    /// that `change` gets counts the copied items.
    pub fn change<T>(
        &mut self,
        place: &Place,
        indexes: &[Value],
        change: impl FnOnce(&mut Value, &mut u64) -> T,
    ) -> Run<T> {
        let copied = &mut self.copied;
        match &mut self.slots[self.base + place.local.0] {
            Slot::Own(value) => {
                let part = part(value, &place.steps, indexes, false, copied)?;
                Ok(change(part, copied))
            }
            Slot::Shared(shared) => {
                let value = &mut *shared.borrow_mut();
                let part = part(value, &place.steps, indexes, false, copied)?;
                Ok(change(part, copied))
            }
        }
    }
}

fn int(index: Option<&Value>) -> i64 {
    match index {
        Some(Value::Int(index)) => *index,
        _ => unreachable!("there is an Int for each `[ ]` of an array"),
    }
}

fn key(index: Option<&Value>) -> Key {
    Key::of(index.expect("there is a key for each `[ ]` of a map"))
}

/// The panic for a key that a map doesn't have.
pub(crate) fn missing_key(key: &Key, span: Span) -> Diagnostic {
    panics::no_key(&panics::shown(key_text(key)), span)
}

/// Goes from a value to a part of it. Everything on the way that others can see
/// too is copied, because it is about to change. With `adds`, a key at the
/// end that the map doesn't have is added, with `()` until the caller puts
/// the real value there.
fn part<'v>(
    mut value: &'v mut Value,
    steps: &[Step],
    indexes: &[Value],
    adds: bool,
    copied: &mut u64,
) -> Run<&'v mut Value> {
    let mut indexes = indexes.iter();
    for (number, step) in steps.iter().enumerate() {
        value = match (&step.kind, value) {
            (StepKind::Field(index), Value::Struct(_, fields)) => {
                &mut fields.change(copied)[*index]
            }
            (StepKind::Index(_), Value::Array(items)) => {
                let index = int(indexes.next());
                let at = position(index, items.len())
                    .ok_or_else(|| panics::no_item(index, &Length::of(items.len()), step.span))?;
                &mut items.change(copied)[at]
            }
            (StepKind::Key(_), Value::Map(table)) => {
                let key = key(indexes.next());
                let is_last = number + 1 == steps.len();
                if table.get(&key).is_none() {
                    if !(adds && is_last) {
                        return Err(missing_key(&key, step.span).into());
                    }
                    map::change(table, copied).insert(key, Value::Unit)
                } else {
                    let table = map::change(table, copied);
                    table.get_mut(&key).expect("the key is there")
                }
            }
            _ => unreachable!("the checker knows which parts a value has"),
        };
    }
    Ok(value)
}

/// An index as a position in an array, if there is an item.
pub(crate) fn position(index: i64, length: usize) -> Option<usize> {
    usize::try_from(index).ok().filter(|&index| index < length)
}
