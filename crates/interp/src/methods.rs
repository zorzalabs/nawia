//! The methods that every program has.

use nawia_diagnostics::Span;
use nawia_types::Method;
use nawia_types::tree::{Expr, Place};

use crate::machine::{Machine, Run};
use crate::map::{self, Key, Table};
use crate::panics::{self, Length, Size};
use crate::places::position;
use crate::value::{Items, Owner, Value};

impl Machine<'_> {
    /// Calls a method that only looks at its value. `span` is the whole call.
    pub fn method(
        &mut self,
        method: Method,
        value: Value,
        args: Vec<Value>,
        span: Span,
    ) -> Run<Value> {
        if method == Method::ToString {
            return Ok(Value::string(self.text(&value, span)?));
        }
        match &value {
            Value::Int(value) => number(method, *value, &args, span),
            Value::Float(value) => float(method, *value, &args, span),
            Value::String(text) => string(method, text, &args, span),
            Value::Array(items) => self.array_method(method, items, &args, span),
            Value::Map(table) => self.map_method(method, table, &args, span),
            Value::Variant(Owner::Option, index, values) => {
                let inside = (*index == 0).then(|| &values[0]);
                self.option_method(method, inside, &args, span)
            }
            Value::Variant(Owner::Result, index, values) => {
                let inside = match index {
                    0 => Ok(&values[0]),
                    _ => Err(&values[0]),
                };
                self.result_method(method, inside, &args, span)
            }
            _ => unreachable!("the other types have only `to_string`"),
        }
    }

    fn map_method(
        &mut self,
        method: Method,
        table: &Table,
        args: &[Value],
        span: Span,
    ) -> Run<Value> {
        let entries = || table.entries();
        Ok(match method {
            Method::MapLength => count(table.len()),
            Method::MapIsEmpty => Value::Bool(table.is_empty()),
            Method::MapGet => Value::option(table.get(&Key::of(&args[0])).cloned()),
            Method::MapContainsKey => Value::Bool(table.get(&Key::of(&args[0])).is_some()),
            Method::MapKeys => Value::array(entries().map(|(key, _)| key.value()).collect()),
            Method::MapValues => Value::array(entries().map(|(_, value)| value.clone()).collect()),
            Method::MapEntries => Value::array(
                entries()
                    .map(|(key, value)| Value::Entry(Items::new(vec![key.value(), value.clone()])))
                    .collect(),
            ),
            Method::MapEach => {
                for (key, value) in entries() {
                    self.call_value(&args[0], vec![key.value(), value.clone()], span)?;
                }
                Value::Unit
            }
            _ => unreachable!("`{}` is no method of a map", method.name()),
        })
    }

    fn array_method(
        &mut self,
        method: Method,
        items: &Items,
        args: &[Value],
        span: Span,
    ) -> Run<Value> {
        // Calls the function in the first argument with one item.
        let mut call = |item: &Value| self.call_value(&args[0], vec![item.clone()], span);
        Ok(match method {
            Method::ArrayLength => count(items.len()),
            Method::ArrayIsEmpty => Value::Bool(items.is_empty()),
            Method::ArrayGet => {
                let at = position(int(&args[0]), items.len());
                Value::option(at.map(|at| items[at].clone()))
            }
            Method::ArrayFirst => Value::option(items.first().cloned()),
            Method::ArrayLast => Value::option(items.last().cloned()),
            Method::ArrayMap => Value::array(items.iter().map(call).collect::<Run<Vec<Value>>>()?),
            Method::ArrayFilter => {
                let mut kept = Vec::new();
                for item in items.iter() {
                    if is_true(&call(item)?) {
                        kept.push(item.clone());
                    }
                }
                Value::array(kept)
            }
            Method::ArrayEach => {
                for item in items.iter() {
                    call(item)?;
                }
                Value::Unit
            }
            Method::ArrayFold => {
                let mut result = args[0].clone();
                for item in items.iter() {
                    result = self.call_value(&args[1], vec![result, item.clone()], span)?;
                }
                result
            }
            Method::ArrayAny => {
                for item in items.iter() {
                    if is_true(&call(item)?) {
                        return Ok(Value::Bool(true));
                    }
                }
                Value::Bool(false)
            }
            Method::ArrayAll => {
                for item in items.iter() {
                    if !is_true(&call(item)?) {
                        return Ok(Value::Bool(false));
                    }
                }
                Value::Bool(true)
            }
            Method::ArrayFind => {
                for item in items.iter() {
                    if is_true(&call(item)?) {
                        return Ok(Value::option(Some(item.clone())));
                    }
                }
                Value::option(None)
            }
            Method::ArrayContains => Value::Bool(items.iter().any(|item| item.equals(&args[0]))),
            Method::ArrayIndexOf => {
                let at = items.iter().position(|item| item.equals(&args[0]));
                Value::option(at.map(count))
            }
            Method::ArrayReversed => Value::array(items.iter().rev().cloned().collect()),
            Method::ArraySorted => Value::array(sorted(items, |a, b| Ok(comes_first(a, b)))?),
            Method::ArraySortedBy => Value::array(sorted(items, |a, b| {
                let answer = self.call_value(&args[0], vec![a.clone(), b.clone()], span)?;
                Ok(is_true(&answer))
            })?),
            Method::ArraySlice => {
                let what = panics::items(&Length::of(items.len()));
                let range = slice(&args[0], &args[1], items.len(), what, span)?;
                Value::array(items[range].to_vec())
            }
            Method::ArrayConcat => match &args[0] {
                Value::Array(others) => Value::array([&**items, &**others].concat()),
                _ => unreachable!("the checker allows only arrays here"),
            },
            Method::ArrayJoin => {
                let parts: Vec<&str> = items.iter().map(text).collect();
                Value::string(parts.join(text(&args[0])))
            }
            _ => unreachable!("`{}` is no method of arrays that only looks", method.name()),
        })
    }

    fn option_method(
        &mut self,
        method: Method,
        value: Option<&Value>,
        args: &[Value],
        span: Span,
    ) -> Run<Value> {
        Ok(match (method, value) {
            (Method::OptionIsSome, _) => Value::Bool(value.is_some()),
            (Method::OptionIsNone, _) => Value::Bool(value.is_none()),
            (Method::OptionUnwrapOr, _) => value.unwrap_or(&args[0]).clone(),
            (Method::OptionOkOr, _) => Value::result(value.cloned().ok_or_else(|| args[0].clone())),
            (Method::OptionMap | Method::OptionAndThen, None) => Value::option(None),
            (Method::OptionMap, Some(value)) => {
                let value = self.call_value(&args[0], vec![value.clone()], span)?;
                Value::option(Some(value))
            }
            (Method::OptionAndThen, Some(value)) => {
                return self.call_value(&args[0], vec![value.clone()], span);
            }
            (Method::OptionExpect, Some(value)) => value.clone(),
            (Method::OptionExpect, None) => {
                return Err(panics::nothing_there(text(&args[0]), "None", span).into());
            }
            _ => unreachable!("`{}` is no method of this type", method.name()),
        })
    }

    fn result_method(
        &mut self,
        method: Method,
        value: Result<&Value, &Value>,
        args: &[Value],
        span: Span,
    ) -> Run<Value> {
        let mut call = |value: &Value| self.call_value(&args[0], vec![value.clone()], span);
        let error = |error: &Value| Value::result(Err(error.clone()));
        let okay = |value: &Value| Value::result(Ok(value.clone()));
        Ok(match (method, value) {
            (Method::ResultIsOk, _) => Value::Bool(value.is_ok()),
            (Method::ResultIsErr, _) => Value::Bool(value.is_err()),
            (Method::ResultUnwrapOr, _) => value.unwrap_or(&args[0]).clone(),
            (Method::ResultOk, _) => Value::option(value.ok().cloned()),
            (Method::ResultMap, Ok(value)) => Value::result(Ok(call(value)?)),
            (Method::ResultMap | Method::ResultAndThen, Err(value)) => error(value),
            (Method::ResultMapErr, Ok(value)) => okay(value),
            (Method::ResultMapErr, Err(value)) => Value::result(Err(call(value)?)),
            (Method::ResultAndThen, Ok(value)) => return call(value),
            (Method::ResultExpect, Ok(value)) => value.clone(),
            (Method::ResultExpect, Err(value)) => {
                let found = panics::shown(format!("Err({})", self.text_inside(value, span)?));
                return Err(panics::nothing_there(text(&args[0]), &found, span).into());
            }
            _ => unreachable!("`{}` is no method of this type", method.name()),
        })
    }

    /// Calls a method that changes an array in its place.
    pub fn change_in_place(
        &mut self,
        method: Method,
        place: &Place,
        args: &[Expr],
        span: Span,
    ) -> Run<Value> {
        let indexes = self.indexes(place)?;
        let mut args = self.values(args)?;
        self.change(place, &indexes, |value, copied| {
            let items = match value {
                Value::Array(items) => items,
                Value::Map(table) => {
                    match method {
                        Method::MapRemove => map::change(table, copied).remove(&Key::of(&args[0])),
                        // Others may still see the old contents, but there is
                        // no need to copy them first.
                        Method::MapClear => *table = Default::default(),
                        _ => unreachable!("`{}` changes no map", method.name()),
                    }
                    return Ok(Value::Unit);
                }
                _ => unreachable!("only arrays and maps have methods that change them"),
            };
            let length = items.len();
            Ok(match method {
                Method::ArrayPush => {
                    items.change(copied).append(&mut args);
                    Value::Unit
                }
                Method::ArrayPop if length == 0 => Value::option(None),
                Method::ArrayPop => Value::option(items.change(copied).pop()),
                Method::ArrayInsert => {
                    let index = int(&args[0]);
                    let at = position(index, length + 1)
                        .ok_or_else(|| panics::no_place(index, &Length::of(length), span))?;
                    items.change(copied).insert(at, args.remove(1));
                    Value::Unit
                }
                Method::ArrayRemove => {
                    let index = int(&args[0]);
                    let at = position(index, length)
                        .ok_or_else(|| panics::no_item(index, &Length::of(length), span))?;
                    items.change(copied).remove(at);
                    Value::Unit
                }
                Method::ArrayClear => {
                    // Others may still see the old contents, but there is no
                    // need to copy them first.
                    *items = Items::new(Vec::new());
                    Value::Unit
                }
                _ => unreachable!("`{}` changes no array", method.name()),
            })
        })?
    }
}

fn number(method: Method, value: i64, args: &[Value], span: Span) -> Run<Value> {
    Ok(match method {
        Method::IntToFloat => Value::Float(value as f64),
        // Only the smallest Int has no positive twin.
        Method::IntAbs => match value.checked_abs() {
            Some(result) => Value::Int(result),
            None => return Err(panics::abs(value, span).into()),
        },
        Method::IntPow => {
            let exponent = int(&args[0]);
            if exponent < 0 {
                return Err(panics::negative_power(value, exponent, span).into());
            }
            match power(value, exponent) {
                Some(result) => Value::Int(result),
                None => {
                    let size = match value > 0 || exponent % 2 == 0 {
                        true => Size::TooBig,
                        false => Size::TooSmall,
                    };
                    return Err(panics::power(size, value, exponent, span).into());
                }
            }
        }
        _ => unreachable!("`{}` is no method of Int", method.name()),
    })
}

/// `base` multiplied with itself `exponent` times, if that fits. The
/// exponent is not negative.
///
/// It squares the base again and again, and uses the squares that the bits
/// of the exponent ask for, so a big exponent needs only a few steps.
fn power(base: i64, exponent: i64) -> Option<i64> {
    let (mut result, mut square, mut rest) = (1_i64, base, exponent);
    loop {
        if rest & 1 == 1 {
            result = result.checked_mul(square)?;
        }
        rest >>= 1;
        if rest == 0 {
            return Some(result);
        }
        // A square that doesn't fit is still needed, so the result can't
        // fit either.
        square = square.checked_mul(square)?;
    }
}

/// The most digits that `to_fixed` writes behind the point.
const MAX_DIGITS: i64 = 100;

fn float(method: Method, value: f64, args: &[Value], span: Span) -> Run<Value> {
    let other = || match args[0] {
        Value::Float(other) => other,
        _ => unreachable!("the checker allows only a Float here"),
    };
    Ok(Value::Float(match method {
        // These give the same result on every machine.
        Method::FloatSqrt => value.sqrt(),
        Method::FloatAbs => value.abs(),
        Method::FloatFloor => value.floor(),
        Method::FloatCeil => value.ceil(),
        Method::FloatRound => value.round(),
        Method::FloatTrunc => value.trunc(),
        // The ones of the operating system differ in the last digit, so
        // these come from a library that compiled programs use too.
        Method::FloatPow => libm::pow(value, other()),
        Method::FloatExp => libm::exp(value),
        Method::FloatLn => libm::log(value),
        Method::FloatSin => libm::sin(value),
        Method::FloatCos => libm::cos(value),
        Method::FloatTan => libm::tan(value),
        Method::FloatAtan2 => libm::atan2(value, other()),
        Method::FloatIsNan => return Ok(Value::Bool(value.is_nan())),
        Method::FloatToInt => {
            let whole = value.trunc();
            // The limits are powers of two, so they are exact as Floats.
            // The upper one is the first number that doesn't fit.
            let limit = i64::MAX as f64;
            if value.is_nan() || whole >= limit || whole < -limit {
                let shown = format!("{value:?}");
                return Err(panics::not_an_int(float_problem(value), &shown, span).into());
            }
            return Ok(Value::Int(whole as i64));
        }
        Method::FloatToFixed => {
            let digits = int(&args[0]);
            if !(0..=MAX_DIGITS).contains(&digits) {
                return Err(panics::digits(digits, span).into());
            }
            let digits = usize::try_from(digits).expect("it was just checked");
            return Ok(Value::string(format!("{value:.digits$}")));
        }
        _ => unreachable!("`{}` is no method of Float", method.name()),
    }))
}

/// Why a Float can't become an Int.
fn float_problem(value: f64) -> panics::NotAnInt {
    match value {
        _ if value.is_nan() => panics::NotAnInt::Nan,
        _ if value > 0.0 => panics::NotAnInt::TooBig,
        _ => panics::NotAnInt::TooSmall,
    }
}

/// Whether `a` has to come before `b` in a sorted array. The checker allows
/// `sorted` only for these types. NaN comes behind all other Floats.
fn comes_first(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => a < b,
        (Value::Float(a), Value::Float(b)) => a < b || (b.is_nan() && !a.is_nan()),
        (Value::String(a), Value::String(b)) => a < b,
        _ => unreachable!("the checker allows `sorted` only for Int, Float and String"),
    }
}

/// The items in order. `comes_first` says whether its first item has to come
/// before its second one. Items stay in their order if neither has to.
///
/// This is a merge sort: runs of 1, 2, 4, ... items that are in order already
/// are merged into runs of twice that length. The function can be one of the
/// program, which may print or answer strangely, so compiled programs have to
/// ask the same questions in the same order. They use the same steps.
fn sorted(
    items: &[Value],
    mut comes_first: impl FnMut(&Value, &Value) -> Run<bool>,
) -> Run<Vec<Value>> {
    let length = items.len();
    let (mut from, mut to) = (items.to_vec(), items.to_vec());
    let mut width = 1;
    while width < length {
        let mut start = 0;
        while start < length {
            let middle = (start + width).min(length);
            let end = (start + 2 * width).min(length);
            let (mut left, mut right) = (start, middle);
            for place in &mut to[start..end] {
                // The left one wins unless the right one has to come first.
                let take_right =
                    right < end && (left == middle || comes_first(&from[right], &from[left])?);
                let next = match take_right {
                    true => &mut right,
                    false => &mut left,
                };
                *place = from[*next].clone();
                *next += 1;
            }
            start = end;
        }
        std::mem::swap(&mut from, &mut to);
        width *= 2;
    }
    Ok(from)
}

fn string(method: Method, value: &str, args: &[Value], span: Span) -> Run<Value> {
    Ok(match method {
        Method::StringLength => count(value.chars().count()),
        Method::StringIsEmpty => Value::Bool(value.is_empty()),
        Method::StringChars => {
            let chars = value.chars();
            Value::array(chars.map(|c| Value::string(c.to_string())).collect())
        }
        Method::StringSlice => {
            let length = value.chars().count();
            let what = panics::characters(&Length::of(length));
            let range = slice(&args[0], &args[1], length, what, span)?;
            let part = value.chars().skip(range.start).take(range.len());
            Value::string(part.collect::<String>())
        }
        Method::StringContains => Value::Bool(value.contains(text(&args[0]))),
        Method::StringStartsWith => Value::Bool(value.starts_with(text(&args[0]))),
        Method::StringEndsWith => Value::Bool(value.ends_with(text(&args[0]))),
        Method::StringParseInt => Value::option(value.parse().ok().map(Value::Int)),
        Method::StringParseFloat => Value::option(parse_float(value).map(Value::Float)),
        Method::StringCodePoint => match value.chars().next() {
            Some(c) => Value::Int(u32::from(c).into()),
            None => return Err(panics::no_character(span).into()),
        },
        Method::StringIndexOf => {
            let at = value.find(text(&args[0]));
            Value::option(at.map(|at| count(value[..at].chars().count())))
        }
        Method::StringSplit => Value::array(match text(&args[0]) {
            // Nothing is between all characters.
            "" => value
                .chars()
                .map(|c| Value::string(c.to_string()))
                .collect(),
            between => value.split(between).map(Value::string).collect(),
        }),
        Method::StringLines => Value::array(lines(value).map(Value::string).collect()),
        Method::StringTrim => Value::string(value.trim()),
        Method::StringReplace => match text(&args[0]) {
            "" => Value::string(value),
            old => Value::string(value.replace(old, text(&args[1]))),
        },
        Method::StringRepeat => {
            let times = usize::try_from(int(&args[0])).unwrap_or(0);
            match value.len().checked_mul(times) {
                Some(length) if length <= MAX_STRING => Value::string(value.repeat(times)),
                _ => return Err(panics::too_long(span).into()),
            }
        }
        // Character by character, with the tables of Unicode. One character
        // can become several: the upper case of `ß` is `SS`.
        Method::StringToUpper => Value::string(
            value
                .chars()
                .flat_map(char::to_uppercase)
                .collect::<String>(),
        ),
        Method::StringToLower => Value::string(
            value
                .chars()
                .flat_map(char::to_lowercase)
                .collect::<String>(),
        ),
        _ => unreachable!("`{}` is no method of String", method.name()),
    })
}

/// The most bytes that a String can have: what fits into a WebAssembly array.
const MAX_STRING: usize = i32::MAX as usize;

/// The lines of a text. Each one ends before a newline, and a carriage return
/// right before that newline doesn't count either. Text behind the last
/// newline is a line too, unless there is none.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let (line, after) = match rest.split_once('\n') {
            Some((line, after)) => (line.strip_suffix('\r').unwrap_or(line), after),
            None => (rest, ""),
        };
        rest = after;
        Some(line)
    })
}

/// Reads a Float the way a program writes it, also with a sign or without a
/// point. Rust allows more: `.5`, `1.` and words such as `infinity`.
fn parse_float(text: &str) -> Option<f64> {
    let is_digit = |c: char| c.is_ascii_digit();
    let has_digits_around =
        |(before, after): (&str, &str)| before.ends_with(is_digit) && after.starts_with(is_digit);
    let is_number = text.chars().all(|c| is_digit(c) || "+-.eE".contains(c))
        && text.split_once('.').is_none_or(has_digits_around);
    // A number that is too big doesn't fit, just like a too big Int.
    let number: Option<f64> = text.parse().ok().filter(|_| is_number);
    number.filter(|number| number.is_finite())
}

/// A length as a value.
fn count(length: usize) -> Value {
    Value::Int(i64::try_from(length).expect("nothing in memory is that long"))
}

fn int(value: &Value) -> i64 {
    match value {
        Value::Int(value) => *value,
        _ => unreachable!("the checker allows only an Int here"),
    }
}

fn text(value: &Value) -> &str {
    match value {
        Value::String(text) => text,
        _ => unreachable!("the checker allows only a String here"),
    }
}

fn is_true(value: &Value) -> bool {
    matches!(value, Value::Bool(true))
}

/// The part of something with this `length` that `slice(from, to)` asks for.
/// `what` says in words how long it is.
fn slice(
    from: &Value,
    to: &Value,
    length: usize,
    what: String,
    span: Span,
) -> Run<std::ops::Range<usize>> {
    let (from, to) = (int(from), int(to));
    match (position(from, length + 1), position(to, length + 1)) {
        (Some(start), Some(end)) if start <= end => Ok(start..end),
        _ => Err(panics::no_slice(from, to, &Length::of(length), what, span).into()),
    }
}
