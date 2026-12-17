//! Compares the type of a value with the type that its place needs.

use nawia_diagnostics::{Edit, Span};

use super::{Body, Want};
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
        }
        self.reports.add(error);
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

/// The edits that turn `x` into `Some(x)`.
fn wrap(variant: &str, span: Span) -> Vec<Edit> {
    vec![
        Edit::new(Span::at(span.start), format!("{variant}(")),
        Edit::new(Span::at(span.end), ")"),
    ]
}
