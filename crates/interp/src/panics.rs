//! The messages of programs that have to stop.
//!
//! Compiled programs give the same messages, so the compiler gets them from
//! here too. It knows the span in advance, but the numbers only when it happens.
//! So it passes something else that stands for them.

use std::fmt::Display;

use nawia_diagnostics::{Diagnostic, Span};
use nawia_types::Method;
use nawia_types::tree::BinaryOp;

/// On which side a number doesn't fit into an Int.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// It is above the biggest one.
    TooBig,
    /// It is below the smallest one.
    TooSmall,
}

/// Says on which side the result of `a op b` is, if it doesn't fit.
pub(crate) fn size(op: BinaryOp, a: i64, b: i64) -> Size {
    let is_positive = match op {
        BinaryOp::Add => a > 0,
        BinaryOp::Subtract => a >= 0,
        BinaryOp::Multiply => (a > 0) == (b > 0),
        // Only the smallest Int divided by -1.
        _ => true,
    };
    match is_positive {
        true => Size::TooBig,
        false => Size::TooSmall,
    }
}

/// `a op b` doesn't fit into an Int.
pub fn overflow(
    op: BinaryOp,
    size: Size,
    a: impl Display,
    b: impl Display,
    span: Span,
) -> Diagnostic {
    let (what, sign) = match op {
        BinaryOp::Add => ("addition", "+"),
        BinaryOp::Subtract => ("subtraction", "-"),
        BinaryOp::Multiply => ("multiplication", "*"),
        _ => ("division", "/"),
    };
    does_not_fit(what, size, span, format!("{a} {sign} {b}"))
}

/// `-a` doesn't fit into an Int.
pub fn negation(a: impl Display, span: Span) -> Diagnostic {
    does_not_fit("negation", Size::TooBig, span, format!("-({a})"))
}

fn does_not_fit(what: &str, size: Size, span: Span, label: String) -> Diagnostic {
    let (size, limit) = match size {
        Size::TooBig => ("big", format!("up to {}", i64::MAX)),
        Size::TooSmall => ("small", format!("down to {}", i64::MIN)),
    };
    Diagnostic::panic(format!("this {what} is too {size} for an Int"), span, label)
        .with_explanation(format!("An Int holds whole numbers {limit}."))
}

/// `a / 0` or `a % 0`
pub fn by_zero(op: BinaryOp, a: impl Display, span: Span) -> Diagnostic {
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

/// How long an array is.
pub(crate) fn items(length: usize) -> String {
    match length {
        0 => "the array is empty".to_string(),
        1 => "the array has 1 item".to_string(),
        _ => format!("the array has {length} items"),
    }
}

/// How long a String is.
pub(crate) fn characters(length: usize) -> String {
    match length {
        0 => "the String is empty".to_string(),
        1 => "the String has 1 character".to_string(),
        _ => format!("the String has {length} characters"),
    }
}

/// `items[index]` in an array with `length` items.
pub(crate) fn no_item(index: i64, length: usize, span: Span) -> Diagnostic {
    let title = format!("there is no item at index {index}");
    let panic = Diagnostic::panic(title, span, items(length));
    match length {
        0 => panic,
        _ => panic.with_explanation(format!(
            "Indexes start at 0, so the last item is at index {}.",
            length - 1
        )),
    }
}

/// `insert(index, item)` far behind the end.
pub(crate) fn no_place(index: i64, length: usize, span: Span) -> Diagnostic {
    let title = format!("a new item can't go to index {index}");
    Diagnostic::panic(title, span, items(length)).with_explanation(match length {
        0 => "In an empty array, the only place is index 0.".to_string(),
        _ => format!("It can go to any index from 0 to {length}, which is the end."),
    })
}

/// `slice(from, to)` that doesn't fit. `what` says how long the value is.
pub(crate) fn no_slice(from: i64, to: i64, length: usize, what: String, span: Span) -> Diagnostic {
    let title = format!("there is no slice from {from} to {to}");
    Diagnostic::panic(title, span, what).with_explanation(format!(
        "A slice starts at its first number and stops before its second one. Here, both can be \
         from 0 to {length}, and the first one can't be the bigger one."
    ))
}

/// `"".code_point()`
pub(crate) fn no_character(span: Span) -> Diagnostic {
    Diagnostic::panic(
        "an empty String has no code point",
        span,
        "the String is empty",
    )
    .with_help("check it first with `is_empty`")
}

/// A failed `expect`. `found` is the value that was there instead.
pub(crate) fn nothing_there(message: &str, found: &str, span: Span) -> Diagnostic {
    stopped_with(message, span, &format!("this is {found}"))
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

/// `span` is code inside of `calls` nested calls.
pub(crate) fn too_deep(span: Span, calls: usize) -> Diagnostic {
    Diagnostic::panic(
        "calls are nested too deeply",
        span,
        format!("this is inside of {calls} calls"),
    )
    .with_explanation(
        "Most often this means that a function calls itself again and again. It needs a case \
         where it stops.",
    )
}

/// A method that the checker knows, but the interpreter doesn't yet.
pub(crate) fn not_yet(method: Method, span: Span) -> Diagnostic {
    Diagnostic::panic(
        format!("`{}` doesn't work yet", method.name()),
        span,
        "Nawia can't run this yet",
    )
    .with_explanation("Nothing is wrong with the program. This part of Nawia is still missing.")
}
