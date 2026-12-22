//! Compares the type of a value with the type that its place needs.

use nawia_diagnostics::{Edit, Span};

use super::{Body, Decider, Want};
use crate::infer::Clash;
use crate::tree::{Expr, ExprKind};
use crate::{Type, errors};

impl Body<'_> {
    /// Makes sure that a value has the type that its place needs.
    pub(super) fn fit(&mut self, mut value: Expr, want: &Want) -> Expr {
        if let Err(clash) = self.unknowns.unify(&value.ty, &want.ty, value.span) {
            self.report_mismatch(&value, want, clash, true);
            value.ty = Type::Error;
        }
        value
    }

    /// Makes sure that a type which is written in the program is the one that
    /// its place needs. Returns whether it is.
    pub(super) fn fit_type(&mut self, ty: &Type, span: Span, want: &Want) -> bool {
        let Err(clash) = self.unknowns.unify(ty, &want.ty, span) else {
            return true;
        };
        let value = Expr {
            ty: ty.clone(),
            ..self.error(span)
        };
        self.report_mismatch(&value, want, clash, false);
        false
    }

    fn report_mismatch(&mut self, value: &Expr, want: &Want, clash: Clash, can_convert: bool) {
        let found = self.unknowns.fill(&value.ty);
        let wanted = self.unknowns.fill(&want.ty);
        let globals = self.globals;
        let decided = match clash {
            Clash::Endless => {
                return self.reports.add(errors::endless_type(value.span));
            }
            Clash::Different(decided) => decided.filter(|&span| span != value.span),
        };
        let mut error = errors::mismatch(value.span, &globals.one(&found), &globals.one(&wanted));
        if let Some(span) = want.why.span {
            error = error.with_label(span, want.why.text.as_str());
        }
        // The type was worked out from other code, so show which.
        if let Some(span) = decided
            && want.why.span != Some(span)
        {
            error = error.with_label(
                span,
                format!("this is why it should be {}", globals.one(&wanted)),
            );
        }
        if want.why.span.is_none() {
            error = error.with_explanation(want.why.text.as_str());
        }
        let is_call = |edit: &Edit| edit.replacement.ends_with("()");
        if can_convert
            && let Some((message, edits)) = self.conversion(value, &found, &wanted)
            && !(self.is_in_constant() && edits.iter().any(is_call))
        {
            error = error.with_fix(message, edits);
        } else if let Some(advice) = self.advice(value, want, &found, &wanted) {
            error = error.with_help(advice);
        }
        self.reports.add(error);
    }

    /// What to do about a value that has the wrong type and can't be turned
    /// into the right one. Often it isn't clear which side is wrong: the value,
    /// or the code that says what it should be. Then each of the two likely
    /// meanings gets its fix.
    fn advice(&self, value: &Expr, want: &Want, found: &Type, wanted: &Type) -> Option<String> {
        let globals = self.globals;
        let (a_found, a_wanted) = (globals.one(found), globals.one(wanted));
        // Whether the type of the value can be written in the other place.
        let can_be_written = *found != Type::Unit && is_whole(found);
        let found_type = globals.show(found);
        // Whether the whole type of that place is in question, and not a part
        // of it, as for the `1` in `let x: Option<String> = Some(1)`.
        let is_all_of = |ty: &Type| self.unknowns.fill(ty) == *wanted;
        if want.why.is_branch {
            return Some(match can_be_written {
                true => format!(
                    "all branches have to give the same type. Change this one to give \
                     {a_wanted}, or the first one to give {a_found}"
                ),
                false => {
                    format!("all branches have to give the same type, so give {a_wanted} here too")
                }
            });
        }
        Some(match &want.why.decider {
            Decider::Written { name, ty } if can_be_written && is_all_of(ty) => {
                let is_text_for_number = matches!(value.kind, ExprKind::String(_))
                    && matches!(wanted, Type::Int | Type::Float);
                match is_text_for_number {
                    true => format!(
                        "if `{name}` should hold text, change the type to `String`. If it \
                         should hold a number, write the number without quotes"
                    ),
                    false => format!(
                        "if `{name}` should hold {a_found}, change the type to `{found_type}`. \
                         If it should hold {a_wanted}, give it one here"
                    ),
                }
            }
            Decider::Result { function, ty }
                if can_be_written && is_all_of(ty) && function != "main" =>
            {
                format!(
                    "if `{function}` should return {a_found}, change its result type to \
                     `{found_type}`. If not, return {a_wanted} here"
                )
            }
            Decider::Param { function, name, ty } if can_be_written && is_all_of(ty) => format!(
                "if `{function}` should take {a_found} here, change the type of its parameter \
                 `{name}` to `{found_type}`. If not, pass {a_wanted}"
            ),
            Decider::Field { name, of, ty } if can_be_written && is_all_of(ty) => format!(
                "if `{name}` should hold {a_found}, change its type in `{of}` to \
                 `{found_type}`. If not, give it {a_wanted} here"
            ),
            Decider::Written { name, .. } => {
                format!("give it {a_wanted} here, or change the type that is written for `{name}`")
            }
            Decider::Variable {
                code,
                ty,
                is_whole: true,
            } if can_be_written && is_all_of(ty) => {
                format!("`{code}` keeps its type. For {a_found}, make a new variable with `let`")
            }
            Decider::Variable { code, ty, .. } if is_all_of(ty) => {
                format!("`{code}` keeps its type, so give it {a_wanted}")
            }
            Decider::Variable {
                code,
                ty,
                is_whole: true,
            } if is_whole(&self.unknowns.fill(ty)) => format!(
                "`{code}` is {} and keeps this type. For values of another type, make a new \
                 variable with `let`",
                globals.one(&self.unknowns.fill(ty))
            ),
            Decider::ClosureParam if is_whole(wanted) => format!(
                "write `{}`, or leave the type out. The code around the closure already says \
                 what it is",
                globals.show(wanted)
            ),
            Decider::First {
                what: what @ "items of an array",
            } => format!(
                "all {what} have the same type, so make this one {a_wanted} too. For values \
                 of different kinds, make an enum with one variant for each kind"
            ),
            Decider::First { what } => {
                format!("all {what} have the same type, so make this one {a_wanted} too")
            }
            Decider::ClosureResults if can_be_written => format!(
                "change this to give {a_wanted}, or the other results of the closure to give \
                 {a_found}"
            ),
            _ => return None,
        })
    }

    /// A way to turn a value into one of another type.
    pub(super) fn conversion(
        &self,
        value: &Expr,
        found: &Type,
        wanted: &Type,
    ) -> Option<(String, Vec<Edit>)> {
        let call = |method: &str| self.call_after(value, method);
        Some(match (found, wanted) {
            (Type::Int, Type::Float) => match value.kind {
                ExprKind::Int(_) if self.code(value.span).bytes().all(|b| b.is_ascii_digit()) => {
                    let end = Span::at(value.span.end);
                    let example = format!("write `{}.0`", self.code(value.span));
                    (example, vec![Edit::new(end, ".0")])
                }
                _ => ("turn it into a Float".to_string(), call("to_float")),
            },
            (Type::Float, Type::Int) => {
                let message = "turn it into an Int. This drops the part after the point";
                (message.to_string(), call("to_int"))
            }
            (Type::Int | Type::Float | Type::Bool, Type::String) => {
                ("turn it into text".to_string(), call("to_string"))
            }
            (Type::String, Type::Int | Type::Float) if let ExprKind::String(text) = &value.kind => {
                // Only quotes around a number are easy to fix.
                let is_number = match wanted {
                    Type::Int => text.parse::<i64>().is_ok(),
                    _ => text.parse::<f64>().is_ok() && text.contains('.'),
                };
                if !is_number || !text.starts_with(|c: char| c.is_ascii_digit()) {
                    return None;
                }
                let message = "a number has no quotes".to_string();
                (message, vec![Edit::new(value.span, text.as_str())])
            }
            (Type::String, Type::Int | Type::Float) => {
                let method = match wanted {
                    Type::Int => "parse_int",
                    _ => "parse_float",
                };
                let message = format!(
                    "`{method}` reads a number from text. It gives an `Option`, because the \
                     text could be something else"
                );
                (message, Vec::new())
            }
            (_, Type::Option(inner)) if **inner == *found => {
                let message = "put it in a `Some`".to_string();
                (message, wrap("Some", value.span))
            }
            (_, Type::Result(inner, _)) if **inner == *found => {
                ("put it in an `Ok`".to_string(), wrap("Ok", value.span))
            }
            (Type::Option(inner), _) if **inner == *wanted => {
                let message = "there may be no value. Use `match` to handle both cases, or \
                               `unwrap_or` to say what to use instead";
                (message.to_string(), Vec::new())
            }
            (Type::Result(inner, _), _) if **inner == *wanted => {
                let message = "this can fail. Use `match` to handle both cases, or `?` to \
                               hand the error to the caller";
                (message.to_string(), Vec::new())
            }
            (Type::Int, Type::Bool) => {
                let end = Span::at(value.span.end);
                let message = "compare it with something".to_string();
                (message, vec![Edit::new(end, " != 0")])
            }
            (Type::Float, Type::Bool) => {
                let end = Span::at(value.span.end);
                let message = "compare it with something".to_string();
                (message, vec![Edit::new(end, " != 0.0")])
            }
            (Type::String | Type::Array(_), Type::Bool) => {
                let mut edits = self.call_after(value, "is_empty");
                edits.insert(0, Edit::new(Span::at(value.span.start), "!"));
                ("ask whether there is something in it".to_string(), edits)
            }
            (Type::Option(_), Type::Bool) => {
                let message = "ask whether there is a value".to_string();
                (message, self.call_after(value, "is_some"))
            }
            (Type::Result(..), Type::Bool) => {
                let message = "ask whether it worked".to_string();
                (message, self.call_after(value, "is_ok"))
            }
            (Type::Function(params, result), _) if params.is_empty() && **result == *wanted => {
                let end = Span::at(value.span.end);
                ("call the function".to_string(), vec![Edit::new(end, "()")])
            }
            (Type::Function(params, result), _) if **result == *wanted => {
                let params: Vec<String> =
                    params.iter().map(|param| self.globals.one(param)).collect();
                let message = format!("it needs {} in `( )`", errors::listed(&params));
                (message, Vec::new())
            }
            _ => return None,
        })
    }

    /// The edits that put `.method()` after a value.
    pub(super) fn call_after(&self, value: &Expr, method: &str) -> Vec<Edit> {
        let end = Span::at(value.span.end);
        let code = self.code(value.span);
        let needs_parentheses = match &value.kind {
            ExprKind::Binary { .. } | ExprKind::Negate(_) | ExprKind::Not(_) => {
                !code.starts_with('(')
            }
            ExprKind::Int(_) | ExprKind::Float(_) => code.starts_with('-'),
            ExprKind::If { .. } | ExprKind::Match { .. } | ExprKind::Block(_) => true,
            _ => false,
        };
        match needs_parentheses {
            true => vec![
                Edit::new(Span::at(value.span.start), "("),
                Edit::new(end, format!(").{method}()")),
            ],
            false => vec![Edit::new(end, format!(".{method}()"))],
        }
    }
}

/// Whether every part of a type is known, so that it can be written down.
fn is_whole(ty: &Type) -> bool {
    !matches!(ty, Type::Unknown(_) | Type::Error | Type::Never)
        && ty.parts().into_iter().all(is_whole)
}

/// The edits that turn `x` into `Some(x)`.
fn wrap(variant: &str, span: Span) -> Vec<Edit> {
    vec![
        Edit::new(Span::at(span.start), format!("{variant}(")),
        Edit::new(Span::at(span.end), ")"),
    ]
}
