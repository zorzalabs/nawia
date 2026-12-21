//! The messages of programs that have to stop.
//!
//! Compiled programs give the same messages, so the compiler gets them from
//! here too. It knows the span in advance, but the numbers only when it happens.
//! So it passes something else that stands for them.

use std::fmt::Display;

use nawia_diagnostics::{Diagnostic, Span};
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

/// How many items or characters something has. The words of a message
/// depend on it. `T` is a number, or something that stands for one: the
/// compiler writes its messages before the numbers are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Length<T> {
    /// Nothing.
    Zero,
    /// One.
    One,
    /// More.
    Many {
        /// How many.
        length: T,
        /// The index of the last one.
        last: T,
    },
}

impl Length<usize> {
    pub(crate) fn of(length: usize) -> Self {
        match length {
            0 => Length::Zero,
            1 => Length::One,
            _ => Length::Many {
                length,
                last: length - 1,
            },
        }
    }
}

impl<T: Display> Length<T> {
    /// The number.
    fn count(&self) -> String {
        match self {
            Length::Zero => "0".to_string(),
            Length::One => "1".to_string(),
            Length::Many { length, .. } => length.to_string(),
        }
    }

    /// The index of the last item, if there is one.
    fn last(&self) -> Option<String> {
        match self {
            Length::Zero => None,
            Length::One => Some("0".to_string()),
            Length::Many { last, .. } => Some(last.to_string()),
        }
    }
}

/// How long an array is.
pub fn items(length: &Length<impl Display>) -> String {
    match length {
        Length::Zero => "the array is empty".to_string(),
        Length::One => "the array has 1 item".to_string(),
        Length::Many { length, .. } => format!("the array has {length} items"),
    }
}

/// How long a String is.
pub fn characters(length: &Length<impl Display>) -> String {
    match length {
        Length::Zero => "the String is empty".to_string(),
        Length::One => "the String has 1 character".to_string(),
        Length::Many { length, .. } => format!("the String has {length} characters"),
    }
}

/// `items[index]` in an array with `length` items.
pub fn no_item(index: impl Display, length: &Length<impl Display>, span: Span) -> Diagnostic {
    let title = format!("there is no item at index {index}");
    let panic = Diagnostic::panic(title, span, items(length));
    match length.last() {
        None => panic,
        Some(last) => panic.with_explanation(format!(
            "Indexes start at 0, so the last item is at index {last}."
        )),
    }
}

/// `insert(index, item)` far behind the end.
pub fn no_place(index: impl Display, length: &Length<impl Display>, span: Span) -> Diagnostic {
    let title = format!("a new item can't go to index {index}");
    Diagnostic::panic(title, span, items(length)).with_explanation(match length {
        Length::Zero => "In an empty array, the only place is index 0.".to_string(),
        _ => format!(
            "It can go to any index from 0 to {}, which is the end.",
            length.count()
        ),
    })
}

/// `slice(from, to)` that doesn't fit. `what` says how long the value is.
pub fn no_slice(
    from: impl Display,
    to: impl Display,
    length: &Length<impl Display>,
    what: String,
    span: Span,
) -> Diagnostic {
    let title = format!("there is no slice from {from} to {to}");
    Diagnostic::panic(title, span, what).with_explanation(format!(
        "A slice starts at its first number and stops before its second one. Here, both can be \
         from 0 to {}, and the first one can't be the bigger one.",
        length.count()
    ))
}

/// `"".code_point()`
pub fn no_character(span: Span) -> Diagnostic {
    Diagnostic::panic(
        "an empty String has no code point",
        span,
        "the String is empty",
    )
    .with_help("check it first with `is_empty`")
}

/// A failed `expect`. `found` is the value that was there instead.
pub fn nothing_there(message: &str, found: &str, span: Span) -> Diagnostic {
    stopped_with(message, span, &format!("this is {found}"))
}

/// `map[key]` with a key that the map doesn't have. `key` is the key as
/// text, the way it looks inside of a value.
pub fn no_key(key: &str, span: Span) -> Diagnostic {
    Diagnostic::panic(
        "the map doesn't have this key",
        span,
        format!("the key is {key}"),
    )
    .with_help(USE_GET_KEY)
}

/// The advice for reading a key that may be missing.
pub const USE_GET_KEY: &str =
    "if the key can be missing, use `get`. It returns an Option instead of stopping";

/// How many characters of a value a message shows. The runtime of compiled
/// programs cuts at the same place.
pub const MAX_SHOWN: usize = 60;

/// Cuts the text of a value for a message.
pub(crate) fn shown(mut text: String) -> String {
    if let Some((end, _)) = text.char_indices().nth(MAX_SHOWN) {
        text.truncate(end);
        text.push_str("...");
    }
    text
}

/// The advice for reading an item that may be missing.
pub const USE_GET: &str =
    "if the item can be missing, use `get`. It returns an Option instead of stopping";

/// `panic(message)`
pub fn by_program(message: &str, span: Span) -> Diagnostic {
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
        false => panic.with_text_of_program(rest),
    }
}

/// `span` is code inside of `calls` nested calls.
pub(crate) fn too_deep(span: Span, calls: usize) -> Diagnostic {
    Diagnostic::panic(
        "calls are nested too deeply",
        span,
        format!("this is inside of {calls} calls"),
    )
    .with_explanation(TOO_DEEP)
}

const TOO_DEEP: &str = "Most often this means that a function calls itself again and again. It \
                        needs a case where it stops.";

/// The same for a compiled program. The engine that runs it only knows which
/// function was running, and `function` is the name of that one.
pub fn too_deep_in(function: Span) -> Diagnostic {
    Diagnostic::panic(
        "calls are nested too deeply",
        function,
        "the program was in this function",
    )
    .with_explanation(TOO_DEEP)
}

/// `a.abs()` doesn't fit into an Int.
pub fn abs(a: impl Display, span: Span) -> Diagnostic {
    does_not_fit("number", Size::TooBig, span, format!("({a}).abs()"))
}

/// `a.pow(b)` doesn't fit into an Int.
pub fn power(size: Size, a: impl Display, b: impl Display, span: Span) -> Diagnostic {
    does_not_fit("power", size, span, format!("({a}).pow({b})"))
}

/// `a.pow(b)` with a negative `b`.
pub fn negative_power(a: impl Display, b: impl Display, span: Span) -> Diagnostic {
    Diagnostic::panic(
        "an Int can't be raised to a negative power",
        span,
        format!("({a}).pow({b})"),
    )
    .with_explanation("The result would be a fraction, and an Int has none.")
    .with_help("turn the number into a Float first: `x.to_float().pow(-2.0)`")
}

/// Why a Float can't become an Int.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAnInt {
    /// It is NaN.
    Nan,
    /// It is above the biggest Int.
    TooBig,
    /// It is below the smallest Int.
    TooSmall,
}

/// `value.to_int()` on a Float that is no whole number of that size.
pub fn not_an_int(problem: NotAnInt, value: impl Display, span: Span) -> Diagnostic {
    let label = format!("this is {value}");
    let size = match problem {
        NotAnInt::Nan => {
            return Diagnostic::panic("NaN can't become an Int", span, label)
                .with_explanation(
                    "NaN means \"not a number\". It comes out of maths that has no answer, \
                     such as `0.0 / 0.0`.",
                )
                .with_help("check it first with `is_nan`");
        }
        NotAnInt::TooBig => Size::TooBig,
        NotAnInt::TooSmall => Size::TooSmall,
    };
    does_not_fit("Float", size, span, label)
}

/// `to_fixed(digits)` with a number of digits that it doesn't write.
pub fn digits(digits: impl Display, span: Span) -> Diagnostic {
    Diagnostic::panic(
        "`to_fixed` writes from 0 to 100 digits behind the point",
        span,
        format!("this asks for {digits}"),
    )
}

/// `repeat` with a result that no String can hold.
pub fn too_long(span: Span) -> Diagnostic {
    Diagnostic::panic(
        "this String would be too long",
        span,
        "the result doesn't fit",
    )
    .with_explanation("A String holds up to 2147483647 bytes.")
}
