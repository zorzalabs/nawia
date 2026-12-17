//! Operators on two values.

use std::cmp::Ordering;

use nawia_diagnostics::{Diagnostic, Span};
use nawia_types::tree::BinaryOp;

use crate::panics;
use crate::value::Value;

/// Works out `left op right`. `&&` and `||` are not here, because they may skip
/// their right side. `span` is the whole expression.
pub(crate) fn operate(
    op: BinaryOp,
    left: &Value,
    right: &Value,
    span: Span,
) -> Result<Value, Diagnostic> {
    match op {
        BinaryOp::Equal => return Ok(Value::Bool(left.equals(right))),
        BinaryOp::NotEqual => return Ok(Value::Bool(!left.equals(right))),
        _ => {}
    }
    Ok(match (left, right) {
        (Value::Int(a), Value::Int(b)) => match compare(op, a.partial_cmp(b)) {
            Some(result) => result,
            None => Value::Int(calculate(op, *a, *b, span)?),
        },
        (Value::Float(a), Value::Float(b)) => match compare(op, a.partial_cmp(b)) {
            Some(result) => result,
            None => Value::Float(match op {
                BinaryOp::Add => a + b,
                BinaryOp::Subtract => a - b,
                BinaryOp::Multiply => a * b,
                BinaryOp::Divide => a / b,
                _ => a % b,
            }),
        },
        // The order of bytes in UTF-8 is also the order of code points.
        (Value::String(a), Value::String(b)) => match compare(op, a.partial_cmp(b)) {
            Some(result) => result,
            None => Value::string([&**a, &**b].concat()),
        },
        _ => unreachable!("the checker allows only numbers and text here"),
    })
}

/// The answer, if `op` compares. NaN has no order, so nothing is true for it.
fn compare(op: BinaryOp, order: Option<Ordering>) -> Option<Value> {
    let answer = match op {
        BinaryOp::Less => order.is_some_and(Ordering::is_lt),
        BinaryOp::LessEqual => order.is_some_and(Ordering::is_le),
        BinaryOp::Greater => order.is_some_and(Ordering::is_gt),
        BinaryOp::GreaterEqual => order.is_some_and(Ordering::is_ge),
        _ => return None,
    };
    Some(Value::Bool(answer))
}

/// Maths with Ints. It never wraps around.
fn calculate(op: BinaryOp, a: i64, b: i64, span: Span) -> Result<i64, Diagnostic> {
    let result = match op {
        BinaryOp::Add => a.checked_add(b),
        BinaryOp::Subtract => a.checked_sub(b),
        BinaryOp::Multiply => a.checked_mul(b),
        _ if b == 0 => return Err(panics::by_zero(op, a, span)),
        BinaryOp::Divide => a.checked_div(b),
        // Rust calls the smallest number % -1 an overflow. It is 0.
        _ => Some(a.wrapping_rem(b)),
    };
    result.ok_or_else(|| panics::overflow(op, a, b, span))
}
