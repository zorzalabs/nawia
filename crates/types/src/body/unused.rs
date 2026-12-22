//! Values that nobody uses.

use nawia_diagnostics::{Diagnostic, Edit, Span};
use nawia_syntax::ast;

use super::{Body, Later, Want, Why};
use crate::tree::{Block, Expr, ExprKind, Stmt, StmtKind};
use crate::{LocalId, Type, errors};

/// Where an unused value stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Place {
    /// In a line of its own. If the next line continues as if it belonged to
    /// this one, that is where it starts.
    Statement { next: Option<Span> },
    /// At the end of a block that gives no value.
    End,
    /// Behind the `=>` of a `match` arm.
    Arm,
}

/// A value that is dropped. Its type may not be known yet.
#[derive(Debug, Clone)]
pub(super) struct Unused {
    span: Span,
    ty: Type,
    place: Place,
    /// Why the place gives no value, if it is not a simple statement.
    why: Option<Why>,
    /// What the code was probably meant to be.
    guess: Option<Guess>,
    /// The type that the function around it returns.
    result: Type,
    /// The variable that was probably meant to change.
    unchanged: Option<LocalId>,
}

/// What the code was probably meant to be.
#[derive(Debug, Clone)]
enum Guess {
    /// `x == 1` for `x = 1`
    Assignment(Span),
    /// `xs.map(...)` with a function that gives nothing.
    Each(Span),
    /// `xs.sorted()`, as if it changed `xs`.
    Change { method: String, receiver: String },
    /// `f` for `f()`
    Call,
    /// A line that starts with `-`, `(` or `[`.
    Continued { start: Span, is_next: bool },
}

impl Want {
    /// Whether the place drops a value, instead of asking for a `()`. If the
    /// first branch of an `if` gives `()`, the others still have to fit it.
    pub(super) fn drops_values(&self, body: &Body) -> bool {
        body.look(&self.ty) == Type::Unit && !self.why.is_branch
    }
}

impl Body<'_> {
    /// Checks an expression whose value goes nowhere.
    pub(super) fn unused_value(
        &mut self,
        value: &ast::Expr,
        why: Option<&Why>,
        place: Place,
    ) -> Expr {
        let kind = &value.kind;
        // Here the values are at the ends of the branches.
        if let ast::ExprKind::If { .. } | ast::ExprKind::Match { .. } | ast::ExprKind::Block(_) =
            kind
        {
            let want = Want {
                ty: Type::Unit,
                why: why.cloned().unwrap_or_else(|| Why::general("")),
            };
            return self.expr(value, Some(&want));
        }
        let typed = self.expr(value, None);
        if matches!(self.look(&typed.ty), Type::Unit | Type::Never | Type::Error) {
            return typed;
        }
        let result = self.frame().result.ty.clone();
        let guess = self.guess(value, place);
        let unchanged = match (&guess, kind) {
            (Some(Guess::Assignment(_)), ast::ExprKind::Binary { left: base, .. })
            | (Some(Guess::Change { .. }), ast::ExprKind::Call { callee: base, .. }) => {
                base_name(base).and_then(|name| self.find_variable(name))
            }
            _ => None,
        };
        self.later.push(Later::Unused(Box::new(Unused {
            span: value.span,
            ty: typed.ty.clone(),
            place,
            why: why.cloned(),
            guess,
            result,
            unchanged,
        })));
        if place != Place::Arm {
            return typed;
        }
        // All arms need to have the same type.
        let span = typed.span;
        Expr {
            kind: ExprKind::Block(Block {
                statements: vec![Stmt {
                    kind: StmtKind::Expr(typed),
                    span,
                }],
                value: None,
                ty: Type::Unit,
                span,
            }),
            ty: Type::Unit,
            span,
        }
    }

    fn guess(&self, value: &ast::Expr, place: Place) -> Option<Guess> {
        let start = Span::new(value.span.start, value.span.start + 1);
        if let Place::Statement { next: Some(start) } = place {
            return Some(Guess::Continued {
                start,
                is_next: true,
            });
        }
        let is_first = {
            let before = self.source[..value.span.start].trim_end();
            before.ends_with(['{', '>']) || place == Place::Arm
        };
        if !is_first && starts_like_a_rest(self.code(start)) {
            return Some(Guess::Continued {
                start,
                is_next: false,
            });
        }
        match &value.kind {
            ast::ExprKind::Binary {
                op: ast::BinaryOp::Equal,
                op_span,
                left,
                ..
            } => is_place(left).then_some(Guess::Assignment(*op_span)),
            ast::ExprKind::Name(_) => Some(Guess::Call),
            ast::ExprKind::Call { callee, .. } => match &callee.kind {
                ast::ExprKind::Field { base, name } => Some(match name.text.as_str() {
                    "map" => Guess::Each(name.span),
                    _ if is_place(base) && self.globals.function_called(&name.text).is_none() => {
                        Guess::Change {
                            method: name.text.clone(),
                            receiver: self.code(base.span).to_string(),
                        }
                    }
                    _ => return None,
                }),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn check_unused(&mut self, unused: &Unused) {
        if !self.options.unused_values {
            return;
        }
        let ty = self.unknowns.fill(&unused.ty);
        // If the type is not known, that is reported on its own.
        if matches!(
            ty,
            Type::Unit | Type::Never | Type::Error | Type::Unknown(_)
        ) {
            return;
        }
        // Then this is also why it never changes.
        if let Some(id) = unused.unchanged {
            self.variables[id.0].is_changed = true;
        }
        let one = self.globals.one(&ty);
        let span = unused.span;
        let is_important = matches!(ty, Type::Option(_) | Type::Result(..));
        let mut message = match &ty {
            Type::Option(_) => errors::unused_option(span, &one),
            Type::Result(..) => errors::unused_result(span, &one),
            _ => errors::unused_value(span, &one),
        };
        if let Some(Why {
            span: Some(span),
            text,
            ..
        }) = &unused.why
        {
            message = message.with_label(*span, text.as_str());
        }
        message = self.with_guess(message, unused, &ty);
        if message.help.is_empty() && !is_important {
            message = message.with_help(
                "to use it, give it a name with `let`. If only what the code does matters, \
                 write `let _ = ...`",
            );
        }
        if is_important {
            let edits = match unused.place {
                Place::Arm => vec![
                    Edit::new(Span::at(span.start), "{ let _ = "),
                    Edit::new(Span::at(span.end), " }"),
                ],
                _ => vec![Edit::new(Span::at(span.start), "let _ = ")],
            };
            message = message.with_fix("if it really doesn't matter, say so", edits);
        }
        // The branches of an `if` at the end of a function are one mistake.
        match &unused.why {
            Some(Why {
                span: Some(why), ..
            }) => self
                .reports
                .join(format!("unused {} {one}", why.start), message),
            _ => self.reports.add(message),
        }
    }

    /// Adds what the code was probably meant to be.
    fn with_guess(&mut self, message: Diagnostic, unused: &Unused, ty: &Type) -> Diagnostic {
        let span = unused.span;
        let start = Span::at(span.start);
        let end = Span::at(span.end);
        match &unused.guess {
            Some(Guess::Assignment(op)) => {
                return message.with_fix(
                    "`==` compares two values. To change the variable, write `=`",
                    vec![Edit::new(*op, "=")],
                );
            }
            Some(Guess::Each(name)) if *ty == Type::Array(Box::new(Type::Unit)) => {
                return message.with_fix(
                    "to only do something with each item, use `each`",
                    vec![Edit::new(*name, "each")],
                );
            }
            Some(Guess::Call) => {
                if let Type::Function(params, _) = ty {
                    return match params.is_empty() {
                        true => {
                            message.with_fix("to call it, add `()`", vec![Edit::new(end, "()")])
                        }
                        false => message.with_help("to call it, add its values in `(...)`"),
                    };
                }
            }
            Some(Guess::Continued { start, is_next }) => {
                let first = self.code(*start);
                let text = match is_next {
                    true => "this line starts a new statement",
                    false => "this starts a new statement",
                };
                let message = match is_next {
                    true => message.with_label(*start, text),
                    false => message,
                };
                return message
                    .with_explanation(format!(
                        "A line that starts with `{first}` is always a new statement. It doesn't \
                         continue the line before it."
                    ))
                    .with_help(match first {
                        "-" => "to continue the line, put the `-` at its end".to_string(),
                        _ => format!("to continue the line, put the `{first}` on it too"),
                    });
            }
            _ => {}
        }
        // A value at the end of an inner block, in a function that returns
        // such a value.
        let result = self.unknowns.fill(&unused.result);
        let is_end = matches!(unused.place, Place::End | Place::Arm);
        if is_end && result == *ty {
            let edits = vec![Edit::new(start, "return ")];
            return message.with_fix("to end the function with this value, write `return`", edits);
        }
        if let (
            true,
            Some(Why {
                span: Some(why), ..
            }),
            Some((name, at)),
        ) = (is_end, &unused.why, self.missing_result)
            && *why == name
        {
            let ty = self.globals.show(ty);
            let edits = vec![Edit::new(Span::at(at), format!(" -> {ty}"))];
            return message.with_fix("if the function should return it, add the type", edits);
        }
        match (&unused.guess, ty, &result) {
            (_, Type::Result(value, error), Type::Result(_, wanted)) if error == wanted => {
                let mut edits = vec![Edit::new(end, "?")];
                // The value inside would be the next one that nobody uses.
                if **value != Type::Unit && unused.place != Place::Arm {
                    edits.insert(0, Edit::new(start, "let _ = "));
                }
                message.with_fix("to return early if it is an `Err`, write `?`", edits)
            }
            (_, Type::Result(..), _) => {
                message.with_help("use `match` to say what happens if it is an `Err`")
            }
            (Some(Guess::Change { method, receiver }), ..) => message.with_help(format!(
                "`{method}` doesn't change `{receiver}`. It gives a new value, so do something \
                 with that"
            )),
            _ => message,
        }
    }
}

/// `-`, `(` and `[` could continue the line before, but never do.
pub(super) fn starts_like_a_rest(code: &str) -> bool {
    code.starts_with(['-', '(', '['])
}

/// The variable in `grid[y].width`.
fn base_name(value: &ast::Expr) -> Option<&str> {
    match &value.kind {
        ast::ExprKind::Name(name) => Some(name),
        ast::ExprKind::Field { base, .. } | ast::ExprKind::Index { base, .. } => base_name(base),
        _ => None,
    }
}

/// Whether the code names a variable or a part of one.
fn is_place(value: &ast::Expr) -> bool {
    base_name(value).is_some()
}
