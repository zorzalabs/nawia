//! The methods that every program has.

use nawia_diagnostics::Span;
use nawia_types::Method;
use nawia_types::tree::{Expr, Place};

use crate::machine::{Machine, Run};
use crate::panics::{self, Length};
use crate::places::position;
use crate::value::{Items, Owner, Value};

/// How much of an error value a failed `expect` shows.
const MAX_SHOWN: usize = 60;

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
            Value::Int(value) => number(method, *value, span),
            Value::Float(value) => float(method, *value, span),
            Value::String(text) => string(method, text, &args, span),
            Value::Array(items) => self.array_method(method, items, &args, span),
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
            _ => return Err(panics::not_yet(method, span).into()),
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
            _ => return Err(panics::not_yet(method, span).into()),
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
                let mut found = format!("Err({})", self.text_inside(value, span)?);
                if let Some((end, _)) = found.char_indices().nth(MAX_SHOWN) {
                    found.truncate(end);
                    found.push_str("...");
                }
                return Err(panics::nothing_there(text(&args[0]), &found, span).into());
            }
            _ => return Err(panics::not_yet(method, span).into()),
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
            let Value::Array(items) = value else {
                unreachable!("only arrays have methods that change them");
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
                _ => return Err(panics::not_yet(method, span).into()),
            })
        })?
    }
}

fn number(method: Method, value: i64, span: Span) -> Run<Value> {
    Ok(match method {
        Method::IntToFloat => Value::Float(value as f64),
        _ => return Err(panics::not_yet(method, span).into()),
    })
}

fn float(method: Method, value: f64, span: Span) -> Run<Value> {
    Ok(match method {
        // The result is the same on every machine, unlike that of `sin`.
        Method::FloatSqrt => Value::Float(value.sqrt()),
        _ => return Err(panics::not_yet(method, span).into()),
    })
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
        _ => return Err(panics::not_yet(method, span).into()),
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
