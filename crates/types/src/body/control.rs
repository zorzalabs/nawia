//! `if`, loops, `return`, `break` and `continue`.

use std::collections::HashMap;

use nawia_diagnostics::{Edit, Span};
use nawia_syntax::ast::{self, Binding, ForNames, Iterable};

use super::{Body, Decider, Variable, VariableKind, Want, Why};
use crate::infer::Origin;
use crate::tree::{Block, Expr, ExprKind, Stmt, StmtKind};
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
            if let ForNames::Entry(key, value) = names {
                let error = errors::not_entries(
                    key.span().to(value.span()),
                    start.span.to(end.span),
                    "a range of numbers",
                );
                self.reports.add(error.with_help(
                    "a range gives one number in each round, so write one name: `for i in`",
                ));
            }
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
        if let ForNames::Entry(key, value) = names {
            return self.for_entries(key, value, array, body);
        }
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
            // Only after a mistake, which is reported.
            ForNames::Entry(key, value) => {
                self.bind(key, Type::Error, VariableKind::Loop);
                self.bind(value, Type::Error, VariableKind::Loop);
                None
            }
        };
        let (body, _) = self.loop_body(body);
        self.scopes.pop();
        (local, body)
    }

    /// `for (key, value) in entries { ... }`
    fn for_entries(
        &mut self,
        key: &Binding,
        value: &Binding,
        array: Expr,
        body: &ast::Block,
    ) -> StmtKind {
        let names = key.span().to(value.span());
        let key_type = self.unknowns.fresh(Origin::Other, names);
        let value_type = self.unknowns.fresh(Origin::Other, names);
        let entry = Type::MapEntry(Box::new(key_type.clone()), Box::new(value_type.clone()));
        let wanted = Type::Array(Box::new(entry.clone()));
        let found = self.look(&array.ty);
        let fits = found.is_settled() || self.unknowns.unify(&wanted, &found, names).is_ok();
        if !fits {
            let one = self.globals.one(&self.unknowns.fill(&found));
            let error = errors::not_entries(names, array.span, &one);
            self.reports.add(match found {
                Type::Map(..) => error.with_fix(
                    "`entries` gives each key of a map with its value",
                    self.call_after(&array, "entries"),
                ),
                Type::Array(_) => error.with_help(
                    "an array gives one item in each round, so write one name: `for item in`",
                ),
                _ => error,
            });
        }
        let part = |ty: Type| if fits { ty } else { Type::Error };
        // The names belong only to the loop.
        self.scopes.push(HashMap::new());
        let key_local = self.bind(key, part(key_type.clone()), VariableKind::Loop);
        let value_local = self.bind(value, part(value_type.clone()), VariableKind::Loop);
        let (mut body, _) = self.loop_body(body);
        self.scopes.pop();
        // The program can't name the entry itself, so this variable is not
        // in any scope. The body takes the key and the value out of it.
        let hidden = Variable::new("_entry", names, part(entry.clone()), VariableKind::Loop);
        let item = self.add_variable(hidden);
        let parts = [
            (key_local, key_type, key.span()),
            (value_local, value_type, value.span()),
        ];
        let mut statements = Vec::new();
        for (index, (local, ty, span)) in parts.into_iter().enumerate() {
            if local.is_none() {
                continue;
            }
            let base = Expr {
                kind: ExprKind::Local(item),
                ty: part(entry.clone()),
                span,
            };
            let value = Expr {
                kind: ExprKind::Field {
                    base: Box::new(base),
                    index,
                },
                ty: part(ty),
                span,
            };
            statements.push(Stmt {
                kind: StmtKind::Let { local, value },
                span,
            });
        }
        statements.append(&mut body.statements);
        body.statements = statements;
        StmtKind::For {
            local: Some(item),
            array,
            body,
        }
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
            Type::Map(..) => error.with_fix(
                "`entries` gives each key with its value: `for (key, value) in`. \
                 `keys` and `values` give only those",
                self.call_after(value, "entries"),
            ),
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
                    let ty = match &want.why.decider {
                        Decider::Result { ty, .. } => self.globals.show(ty),
                        _ => String::new(),
                    };
                    let function = match &want.why.decider {
                        Decider::Result { function, .. } => Some((function.as_str(), ty.as_str())),
                        _ => None,
                    };
                    let error = errors::return_without_value(span, &wanted, function);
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
