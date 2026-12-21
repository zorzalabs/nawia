//! Constants: the `let`s outside of functions.
//!
//! A constant can use others that are declared further down. So they are put
//! in order first, and then checked one after the other. At the end, the
//! numbers are worked out, because a constant that would stop the program is
//! better found now.

use nawia_diagnostics::Span;
use nawia_syntax::ast::{self, BinaryOp, StringPart};

use crate::declarations::{Globals, Value};
use crate::reports::Reports;
use crate::tree::{Expr, ExprKind};
use crate::{ConstantId, errors};

/// What was found in the value of a constant.
#[derive(Debug, Default, Clone)]
struct Found {
    /// The other constants in it.
    uses: Vec<(ConstantId, Span)>,
    /// Whether there is something that a constant can't have.
    is_broken: bool,
}

/// The order in which the constants have to be checked and worked out. Those
/// that can't be are not in it, and are reported.
pub(crate) fn order(
    globals: &Globals,
    items: &[&ast::Constant],
    reports: &mut Reports,
) -> Vec<ConstantId> {
    let found: Vec<Found> = (items.iter())
        .map(|item| {
            let mut found = Found::default();
            look_into(globals, &item.value, &mut found, reports);
            found
        })
        .collect();

    // Follows the uses from constant to constant. As for structs, a list holds
    // the way to the current one, because there can be very many in a row.
    let mut order = Vec::new();
    let mut is_done = vec![false; items.len()];
    let mut is_circle = vec![false; items.len()];
    for start in 0..items.len() {
        let mut path = match is_done[start] {
            true => continue,
            false => vec![(start, 0)],
        };
        let mut is_on_path = std::collections::HashSet::from([start]);
        while let Some((current, next)) = path.last_mut() {
            let current = *current;
            let Some(&(ConstantId(used), _)) = found[current].uses.get(*next) else {
                is_done[current] = true;
                is_on_path.remove(&current);
                path.pop();
                if !found[current].is_broken && !is_circle[current] {
                    order.push(ConstantId(current));
                }
                continue;
            };
            *next += 1;
            if is_on_path.contains(&used) {
                let from = path.iter().position(|(step, _)| *step == used);
                let circle = &path[from.expect("it is on the path")..];
                let steps: Vec<(&str, Span)> = (circle.iter())
                    .map(|&(step, next)| {
                        let (id, span) = found[step].uses[next - 1];
                        (globals.constants[id.0].name.as_str(), span)
                    })
                    .collect();
                reports.add(errors::constant_circle(&steps));
                for (step, _) in circle {
                    is_circle[*step] = true;
                }
            } else if !is_done[used] {
                is_on_path.insert(used);
                path.push((used, 0));
            }
        }
    }
    order
}

/// Finds the constants in a value, and reports what can't be there.
fn look_into(globals: &Globals, value: &ast::Expr, found: &mut Found, reports: &mut Reports) {
    let mut not_allowed = |what: &str, span: Span| {
        found.is_broken = true;
        reports.add(errors::not_constant(what, span));
    };
    let mut parts: Vec<&ast::Expr> = Vec::new();
    match &value.kind {
        ast::ExprKind::Int(_)
        | ast::ExprKind::Float(_)
        | ast::ExprKind::Bool(_)
        | ast::ExprKind::Unit
        | ast::ExprKind::Variant { .. } => {}
        ast::ExprKind::String(text) => {
            if text.iter().any(|part| matches!(part, StringPart::Code(_))) {
                not_allowed("a text with values in it", value.span);
            }
        }
        ast::ExprKind::Name(name) => match globals.values.get(name) {
            Some(&Value::Constant(id)) => found.uses.push((id, value.span)),
            Some(Value::Function(_)) => not_allowed("a function", value.span),
            // It is unknown, or `pi`.
            None => {}
        },
        ast::ExprKind::Paren(inner) | ast::ExprKind::Unary { operand: inner, .. } => {
            parts.push(inner);
        }
        ast::ExprKind::Binary { left, right, .. } => parts.extend([&**left, &**right]),
        ast::ExprKind::Array(items) | ast::ExprKind::Error(items) => parts.extend(items),
        ast::ExprKind::Struct { fields, .. } => {
            parts.extend(fields.iter().map(|(_, value)| value));
        }
        // `Some(1)` looks like a call.
        ast::ExprKind::Call { callee, args }
            if matches!(callee.kind, ast::ExprKind::Variant { .. }) =>
        {
            parts.extend(args);
        }
        ast::ExprKind::Map(entries) => {
            parts.extend(entries.iter().flat_map(|(key, value)| [key, value]));
        }
        ast::ExprKind::Call { .. } => not_allowed("a call", value.span),
        ast::ExprKind::Closure { .. } => not_allowed("a function", value.span),
        _ => not_allowed("this", value.span),
    }
    for part in parts {
        look_into(globals, part, found, reports);
    }
}

/// The numbers in the constants, as far as they are whole numbers. A Float can
/// never stop the program, so those don't matter.
#[derive(Debug, Default)]
pub(crate) struct Numbers(pub Vec<Option<i64>>);

impl Numbers {
    /// Works out a value. It is `None` if it isn't an `Int`, or if there is a
    /// mistake, which is then reported.
    pub fn work_out(&self, value: &Expr, reports: &mut Reports) -> Option<i64> {
        let result = match &value.kind {
            ExprKind::Int(number) => return Some(*number),
            ExprKind::Constant(id) => return self.0.get(id.0).copied().flatten(),
            ExprKind::Negate(inner) => self.work_out(inner, reports)?.checked_neg(),
            ExprKind::Binary { op, left, right } => {
                let left = self.work_out(left, reports);
                let right = self.work_out(right, reports);
                let (left, right) = (left?, right?);
                match op {
                    BinaryOp::Add => left.checked_add(right),
                    BinaryOp::Subtract => left.checked_sub(right),
                    BinaryOp::Multiply => left.checked_mul(right),
                    BinaryOp::Divide | BinaryOp::Remainder if right == 0 => {
                        reports.add(errors::constant_by_zero(value.span));
                        return None;
                    }
                    BinaryOp::Divide => left.checked_div(right),
                    // Rust calls the smallest number % -1 an overflow. It is 0.
                    BinaryOp::Remainder => Some(left.wrapping_rem(right)),
                    _ => return None,
                }
            }
            ExprKind::Not(inner) => {
                self.work_out(inner, reports);
                return None;
            }
            ExprKind::Array(parts) | ExprKind::Variant { values: parts, .. } => {
                for part in parts {
                    self.work_out(part, reports);
                }
                return None;
            }
            ExprKind::Struct(fields) => {
                for (_, part) in fields {
                    self.work_out(part, reports);
                }
                return None;
            }
            ExprKind::Map(entries) => {
                for (key, value) in entries {
                    self.work_out(key, reports);
                    self.work_out(value, reports);
                }
                return None;
            }
            _ => return None,
        };
        if result.is_none() {
            reports.add(errors::constant_too_big(value.span));
        }
        result
    }
}
