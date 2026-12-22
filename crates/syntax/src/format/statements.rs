//! Statements.

use crate::ast::*;

use super::doc::Doc;
use super::items::{Shape, declaration_start};
use super::{Formatter, concat};

impl Formatter<'_> {
    pub(super) fn statement(&mut self, statement: &Stmt) -> Doc {
        match &statement.kind {
            StmtKind::Let {
                mutable,
                name,
                ty,
                value,
            } => {
                let keyword = match mutable {
                    true => "var",
                    false => "let",
                };
                let ty = ty.as_ref().map(|ty| self.ty(ty));
                let start = declaration_start(keyword, binding(name), ty.as_deref());
                concat([Doc::text(start), self.expr(value)])
            }
            StmtKind::Assign { target, op, value } => {
                let sign = match op {
                    Some(op) => format!(" {}= ", op.symbol()),
                    None => " = ".to_string(),
                };
                concat([self.expr(target), Doc::text(sign), self.expr(value)])
            }
            StmtKind::While { condition, body } => {
                let start = concat([Doc::text("while "), self.condition(condition)]);
                self.with_block(start, body)
            }
            StmtKind::For {
                names,
                iterable,
                body,
            } => {
                let names = match names {
                    ForNames::One(name) => binding(name).to_string(),
                    ForNames::Entry(key, value) => {
                        format!("({}, {})", binding(key), binding(value))
                    }
                };
                let iterable = match iterable {
                    Iterable::Range {
                        start,
                        end,
                        inclusive,
                    } => {
                        let dots = match inclusive {
                            true => "..=",
                            false => "..",
                        };
                        concat([self.expr(start), Doc::text(dots), self.expr(end)])
                    }
                    Iterable::Value(value) => self.condition(value),
                };
                let start = concat([Doc::text(format!("for {names} in ")), iterable]);
                self.with_block(start, body)
            }
            StmtKind::Expr(value) => self.expr(value),
            // Can't be in a program without mistakes.
            StmtKind::Error => Doc::text(self.slice(statement.span)),
        }
    }

    /// What stands between a keyword and a block. If operators or a chain of
    /// calls split it over several lines, those lines move further to the
    /// right than the block below them.
    pub(super) fn condition(&mut self, condition: &Expr) -> Doc {
        match condition.kind {
            ExprKind::Binary { .. } => Doc::indent(self.expr(condition)),
            ExprKind::Call { .. }
            | ExprKind::Index { .. }
            | ExprKind::Field { .. }
            | ExprKind::Try(_) => self.chain(condition, true),
            _ => self.expr(condition),
        }
    }

    /// The start of a loop with its block. They are one group: if the line
    /// gets too long, the block opens first, and that is often enough.
    fn with_block(&mut self, start: Doc, body: &Block) -> Doc {
        let shape = match self.is_on_one_line(body) {
            true => Shape::Shared,
            false => Shape::Open,
        };
        let all = concat([start, Doc::text(" "), self.block(body, shape)]);
        match shape {
            Shape::Shared => Doc::whole_group_if(all, false),
            _ => Doc::group(all),
        }
    }
}

fn binding(binding: &Binding) -> &str {
    match binding {
        Binding::Name(name) => &name.text,
        Binding::Ignore(_) => "_",
    }
}
