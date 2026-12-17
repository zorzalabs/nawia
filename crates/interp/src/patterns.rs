//! `match` and its patterns.

use nawia_types::tree::{Arm, Expr, Pattern};

use crate::machine::{Machine, Run};
use crate::value::Value;

impl Machine<'_> {
    pub fn match_expr(&mut self, subject: &Expr, arms: &[Arm]) -> Run<Value> {
        let subject = self.eval(subject)?;
        for arm in arms {
            if !self.fits(&arm.pattern, &subject) {
                continue;
            }
            if let Some(guard) = &arm.guard
                && !self.condition(guard)?
            {
                continue;
            }
            // The names in the pattern hold what the arm needs. If nothing else
            // holds the rest, changing those parts needs no copy.
            drop(subject);
            return self.eval(&arm.body);
        }
        unreachable!("the checker makes sure that the arms cover everything")
    }

    /// Whether a value looks like the pattern says. The names in the pattern
    /// get their values on the way. If it doesn't fit in the end, that doesn't
    /// matter, because no other code uses these names.
    fn fits(&mut self, pattern: &Pattern, value: &Value) -> bool {
        match (pattern, value) {
            (Pattern::Any, _) => true,
            (Pattern::Name(local), value) => {
                self.declare(*local, value.clone());
                true
            }
            (Pattern::Int(wanted), Value::Int(value)) => wanted == value,
            (Pattern::Range(first, last), Value::Int(value)) => (first..=last).contains(&value),
            (Pattern::String(wanted), Value::String(value)) => **wanted == **value,
            (Pattern::Bool(wanted), Value::Bool(value)) => wanted == value,
            (Pattern::Variant(wanted, patterns), Value::Variant(_, index, values)) => {
                *wanted == *index as usize
                    && (patterns.iter().zip(values.iter()))
                        .all(|(pattern, value)| self.fits(pattern, value))
            }
            (Pattern::Struct(patterns), Value::Struct(_, fields)) => {
                (patterns.iter()).all(|(index, pattern)| self.fits(pattern, &fields[*index]))
            }
            (Pattern::Or(patterns), value) => {
                patterns.iter().any(|pattern| self.fits(pattern, value))
            }
            _ => unreachable!("the checker allows only patterns of the right type"),
        }
    }
}
