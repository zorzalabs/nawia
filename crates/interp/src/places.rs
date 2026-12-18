//! Changing variables and parts of them, as in `grid[y][x] = true`.
//!
//! The change happens inside of the variable. Taking the value out, changing it
//! and putting it back would be simpler, but then two sides would hold it for a
//! moment, and all of it would be copied each time.

use nawia_diagnostics::Span;
use nawia_types::tree::{BinaryOp, Expr, Place, Step, StepKind};

use crate::machine::{Machine, Run, Slot};
use crate::operators::operate;
use crate::panics::{self, Length};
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
        // The old value is freed after the change, when nothing is borrowed.
        let old = self.change(place, &indexes, |place, _| std::mem::replace(place, value))?;
        drop(old);
        Ok(())
    }

    /// Works out the positions in the `[ ]` of a place.
    pub fn indexes(&mut self, place: &Place) -> Run<Vec<i64>> {
        let mut indexes = Vec::new();
        for step in &place.steps {
            if let StepKind::Index(index) = &step.kind {
                indexes.push(self.int(index)?);
            }
        }
        Ok(indexes)
    }

    /// The value of a place. Nothing is copied for this.
    fn read(&self, place: &Place, indexes: &[i64]) -> Run<Value> {
        let mut value = self.get(place.local);
        let mut indexes = indexes.iter();
        for step in &place.steps {
            value = match (&step.kind, &value) {
                (StepKind::Field(index), Value::Struct(_, fields)) => fields[*index].clone(),
                (StepKind::Index(_), Value::Array(items)) => {
                    let index = *indexes.next().expect("there is one for each `[ ]`");
                    let at = position(index, items.len()).ok_or_else(|| {
                        panics::no_item(index, &Length::of(items.len()), step.span)
                    })?;
                    items[at].clone()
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
        indexes: &[i64],
        change: impl FnOnce(&mut Value, &mut u64) -> T,
    ) -> Run<T> {
        let copied = &mut self.copied;
        match &mut self.slots[self.base + place.local.0] {
            Slot::Own(value) => {
                let part = part(value, &place.steps, indexes, copied)?;
                Ok(change(part, copied))
            }
            Slot::Shared(shared) => {
                let value = &mut *shared.borrow_mut();
                let part = part(value, &place.steps, indexes, copied)?;
                Ok(change(part, copied))
            }
        }
    }
}

/// Goes from a value to a part of it. Everything on the way that others can see
/// too is copied, because it is about to change.
fn part<'v>(
    mut value: &'v mut Value,
    steps: &[Step],
    indexes: &[i64],
    copied: &mut u64,
) -> Run<&'v mut Value> {
    let mut indexes = indexes.iter();
    for step in steps {
        value = match (&step.kind, value) {
            (StepKind::Field(index), Value::Struct(_, fields)) => {
                &mut fields.change(copied)[*index]
            }
            (StepKind::Index(_), Value::Array(items)) => {
                let index = *indexes.next().expect("there is one for each `[ ]`");
                let at = position(index, items.len())
                    .ok_or_else(|| panics::no_item(index, &Length::of(items.len()), step.span))?;
                &mut items.change(copied)[at]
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
