//! `if`, loops, `return`, `break` and `continue`.

use std::collections::HashMap;

use nawia_diagnostics::{Edit, Span};
use nawia_syntax::ast::{self, ForNames, Iterable};

use super::{Body, VariableKind, Want, Why};
use crate::tree::{Block, Expr, ExprKind, StmtKind};
use crate::{Type, errors};

/// The branches of an `if` or `match`, which all have to give the same type.
/// Either the context says which one, or the first branch does.
pub(super) struct Branches {
    pub want: Option<Want>,
    ty: Type,
}

impl Branches {
    pub fn new(want: Option<&Want>) -> Self {
        Branches {
            want: want.cloned(),
            ty: Type::Never,
        }
    }

    /// Takes note of the type of a branch. `span` is the code of its value.
    pub fn add(&mut self, body: &Body, ty: &Type, span: Span) {
        if self.ty.is_settled() {
            self.ty = ty.clone();
        }
        if self.want.is_none() && !ty.is_settled() {
            let one = body.globals.one(&body.unknowns.fill(ty));
            self.want = Some(Want {
                ty: ty.clone(),
                why: Why {
                    is_branch: true,
                    ..Why::new(span, format!("the first branch gives {one}"))
                },
            });
        }
    }

    /// The type of the whole expression.
    pub fn finish(self) -> Type {
        self.ty
    }
}

/// The code that gives a block its value, or else its closing brace.
pub(super) fn value_span(block: &Block) -> Span {
    match &block.value {
        Some(value) => value.span,
        None => Span::new(block.span.end.saturating_sub(1), block.span.end),
    }
}

impl Body<'_> {
    pub(super) fn condition(&mut self, condition: &ast::Expr, of: &str) -> Expr {
        let want = Want {
            ty: Type::Bool,
            why: Why::general(format!("The condition of {of} has to be a Bool.")),
        };
        self.expr(condition, Some(&want))
    }

    pub(super) fn if_expr(
        &mut self,
        condition: &ast::Expr,
        then: &ast::Block,
        otherwise: Option<&ast::Expr>,
        want: Option<&Want>,
        span: Span,
    ) -> Expr {
        let condition = Box::new(self.condition(condition, "an `if`"));
        let Some(otherwise) = otherwise else {
            return self.lonely_if(condition, then, want, span);
        };
        let mut branches = Branches::new(want);
        let then = self.block(then, branches.want.clone().as_ref());
        branches.add(self, &then.ty, value_span(&then));
        let otherwise = self.expr(otherwise, branches.want.clone().as_ref());
        branches.add(self, &otherwise.ty, otherwise.span);
        Expr {
            kind: ExprKind::If {
                condition,
                then,
                otherwise: Some(Box::new(otherwise)),
            },
            ty: branches.finish(),
            span,
        }
    }

    /// An `if` without an `else`, which gives `()`.
    fn lonely_if(
        &mut self,
        condition: Box<Expr>,
        then: &ast::Block,
        want: Option<&Want>,
        span: Span,
    ) -> Expr {
        let mut ty = Type::Unit;
        let mut then_want = Some(Want {
            ty: Type::Unit,
            why: Why::general("An `if` without an `else` gives no value."),
        });
        if let Some(want) = want
            && (self.unknowns.unify(&Type::Unit, &want.ty, span)).is_err()
        {
            let wanted = self.globals.one(&self.unknowns.fill(&want.ty));
            let keyword = Span::new(span.start, span.start + "if".len());
            let error = errors::if_without_else(keyword, &wanted);
            self.reports.add(match want.why.span {
                Some(span) => error.with_label(span, want.why.text.as_str()),
                None => error,
            });
            ty = Type::Error;
            then_want = None;
        }
        let then = self.block(then, then_want.as_ref());
        Expr {
            kind: ExprKind::If {
                condition,
                then,
                otherwise: None,
            },
            ty,
            span,
        }
    }

    /// The body of a loop, and whether there is a `break` that ends the loop.
    fn loop_body(&mut self, body: &ast::Block) -> (Block, bool) {
        let want = Want {
            ty: Type::Unit,
            why: Why::general("The body of a loop gives no value."),
        };
        self.frame().loops.push(false);
        let body = self.block(body, Some(&want));
        let has_break = self.frame().loops.pop().expect("it was added above");
        (body, has_break)
    }

    pub(super) fn while_loop(&mut self, condition: &ast::Expr, body: &ast::Block) -> StmtKind {
        let condition = self.condition(condition, "a `while`");
        let (body, has_break) = self.loop_body(body);
        StmtKind::While {
            // Only the word itself counts. Working out conditions would make
            // it hard to say which loops are endless.
            never_ends: matches!(condition.kind, ExprKind::Bool(true)) && !has_break,
            condition,
            body,
        }
    }

    pub(super) fn for_loop(
        &mut self,
        names: &ForNames,
        iterable: &Iterable,
        body: &ast::Block,
    ) -> StmtKind {
        if let Iterable::Range {
            start,
            end,
            inclusive,
        } = iterable
        {
            let want = Want {
                ty: Type::Int,
                why: Why::general("A range counts from one Int to another."),
            };
            let start = self.expr(start, Some(&want));
            let end = self.expr(end, Some(&want));
            let (local, body) = self.for_body(names, Type::Int, body);
            return StmtKind::ForRange {
                local,
                start,
                end,
                inclusive: *inclusive,
                body,
            };
        }
        let Iterable::Value(array) = iterable else {
            unreachable!("there are only two kinds");
        };
        let array = self.expr(array, None);
        let item = match self.look(&array.ty) {
            Type::Array(item) => *item,
            ty if ty.is_settled() => Type::Error,
            ty => {
                self.report_loop(&array, &ty);
                Type::Error
            }
        };
        let (local, body) = self.for_body(names, item, body);
        StmtKind::For { local, array, body }
    }

    fn for_body(
        &mut self,
        names: &ForNames,
        item: Type,
        body: &ast::Block,
    ) -> (Option<crate::LocalId>, Block) {
        // The names belong only to the loop.
        self.scopes.push(HashMap::new());
        let local = match names {
            ForNames::One(name) => self.bind(name, item, VariableKind::Loop),
            ForNames::Entry(key, value) => {
                self.reports
                    .join("map", errors::no_maps(key.span().to(value.span())));
                self.bind(key, Type::Error, VariableKind::Loop);
                self.bind(value, Type::Error, VariableKind::Loop);
                None
            }
        };
        let (body, _) = self.loop_body(body);
        self.scopes.pop();
        (local, body)
    }

    fn report_loop(&mut self, value: &Expr, ty: &Type) {
        if matches!(ty, Type::Unknown(_)) {
            return self.need_type(ty);
        }
        let error = errors::bad_loop(value.span, &self.globals.one(&self.unknowns.fill(ty)));
        let start = Span::at(value.span.start);
        self.reports.add(match ty {
            Type::Int => error.with_fix(
                "to count up to this number, write a range",
                vec![Edit::new(start, "0..")],
            ),
            Type::String => error.with_fix(
                "`chars` gives an array with all the characters",
                self.call_after(value, "chars"),
            ),
            Type::Option(_) => error.with_help("use `match` to get to the value in the Option"),
            _ => error,
        });
    }

    pub(super) fn return_expr(&mut self, value: Option<&ast::Expr>, span: Span) -> Expr {
        let want = self.frame().result.clone();
        let value = match value {
            Some(value) => Some(Box::new(self.expr(value, Some(&want)))),
            None => {
                if self.unknowns.unify(&Type::Unit, &want.ty, span).is_err() {
                    let wanted = self.globals.one(&self.unknowns.fill(&want.ty));
                    let error = errors::return_without_value(span, &wanted);
                    self.reports.add(match want.why.span {
                        Some(span) => error.with_label(span, want.why.text.as_str()),
                        None => error,
                    });
                }
                None
            }
        };
        Expr {
            kind: ExprKind::Return(value),
            ty: Type::Never,
            span,
        }
    }

    /// `break` or `continue`
    pub(super) fn jump(&mut self, kind: ExprKind, span: Span) -> Expr {
        if let Some(has_break) = self.frame().loops.last_mut() {
            *has_break |= kind == ExprKind::Break;
        } else {
            let is_in_closure = self.frames.len() > 1 && {
                let outside = &self.frames[..self.frames.len() - 1];
                outside.iter().any(|frame| !frame.loops.is_empty())
            };
            let error = errors::outside_of_loop(self.code(span), span, is_in_closure);
            self.reports.add(error);
        }
        Expr {
            kind,
            ty: Type::Never,
            span,
        }
    }
}
