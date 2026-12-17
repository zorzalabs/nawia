//! The messages of programs that have to stop.
//!
//! Compiled programs give the same messages. They know the span in advance, but
//! the values only when it happens, so the values are kept in a few places.

use nawia_diagnostics::{Diagnostic, Span};
use nawia_types::tree::BinaryOp;

/// `a op b` doesn't fit into an Int.
pub(crate) fn overflow(op: BinaryOp, a: i64, b: i64, span: Span) -> Diagnostic {
    let (what, sign, is_positive) = match op {
        BinaryOp::Add => ("addition", "+", a > 0),
        BinaryOp::Subtract => ("subtraction", "-", a >= 0),
        BinaryOp::Multiply => ("multiplication", "*", (a > 0) == (b > 0)),
        // Only the smallest Int divided by -1.
        _ => ("division", "/", true),
    };
    too_big(what, is_positive, span, format!("{a} {sign} {b}"))
}

/// `-a` doesn't fit into an Int.
pub(crate) fn negation(a: i64, span: Span) -> Diagnostic {
    too_big("negation", true, span, format!("-({a})"))
}

fn too_big(what: &str, is_positive: bool, span: Span, label: String) -> Diagnostic {
    let (size, limit) = match is_positive {
        true => ("big", format!("up to {}", i64::MAX)),
        false => ("small", format!("down to {}", i64::MIN)),
    };
    Diagnostic::panic(format!("this {what} is too {size} for an Int"), span, label)
        .with_explanation(format!("An Int holds whole numbers {limit}."))
}

/// `a / 0` or `a % 0`
pub(crate) fn by_zero(op: BinaryOp, a: i64, span: Span) -> Diagnostic {
    let sign = match op {
        BinaryOp::Divide => "/",
        _ => "%",
    };
    Diagnostic::panic(
        "an Int can't be divided by zero",
        span,
        format!("{a} {sign} 0"),
    )
    .with_help("if this number can be zero, check it first")
}

/// `items[index]` in an array with `length` items.
pub(crate) fn no_item(index: i64, length: usize, span: Span) -> Diagnostic {
    let count = match length {
        0 => "the array is empty".to_string(),
        1 => "the array has 1 item".to_string(),
        _ => format!("the array has {length} items"),
    };
    let panic = Diagnostic::panic(format!("there is no item at index {index}"), span, count);
    match length {
        0 => panic,
        _ => panic.with_explanation(format!(
            "Indexes start at 0, so the last item is at index {}.",
            length - 1
        )),
    }
}

/// The advice for reading an item that may be missing.
pub(crate) const USE_GET: &str =
    "if the item can be missing, use `get`. It returns an Option instead of stopping";

/// `panic(message)`
pub(crate) fn by_program(message: &str, span: Span) -> Diagnostic {
    stopped_with(message, span, "the program stops here")
}

/// A message from the program. Its first line is the title.
fn stopped_with(message: &str, span: Span, label: &str) -> Diagnostic {
    let (title, rest) = message.split_once('\n').unwrap_or((message, ""));
    let title = match title.is_empty() {
        true => "the program gave no reason",
        false => title,
    };
    let panic = Diagnostic::panic(title, span, label);
    match rest.is_empty() {
        true => panic,
        false => panic.with_explanation(rest),
    }
}

/// `span` is a call inside of `calls` others.
pub(crate) fn too_deep(span: Span, calls: usize) -> Diagnostic {
    Diagnostic::panic(
        "calls are nested too deeply",
        span,
        format!("this call is inside of {calls} others"),
    )
    .with_explanation(
        "Most often this means that a function calls itself again and again. It needs a case \
         where it stops.",
    )
}

/// Something that the checker knows, but the interpreter doesn't yet.
pub(crate) fn not_yet(what: &str, span: Span) -> Diagnostic {
    Diagnostic::panic(
        format!("{what} doesn't work yet"),
        span,
        "Nawia can't run this yet",
    )
    .with_explanation("Nothing is wrong with the program. This part of Nawia is still missing.")
}
