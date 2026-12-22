//! Blocks and statements.

use std::collections::HashMap;

use nawia_diagnostics::Span;
use nawia_syntax::ast::{self, Binding};

use super::unused::{Place, starts_like_a_rest};
use super::{Body, Decider, Variable, VariableKind, Want, Why};
use crate::declarations::words;
use crate::tree::{Block, Stmt, StmtKind};
use crate::{LocalId, Type, errors};

impl Body<'_> {
    pub(super) fn block(&mut self, block: &ast::Block, want: Option<&Want>) -> Block {
        self.scopes.push(HashMap::new());
        let block = self.block_here(block, want);
        self.scopes.pop();
        block
    }

    /// Checks a block without giving it a scope of its own.
    pub(super) fn block_here(&mut self, block: &ast::Block, want: Option<&Want>) -> Block {
        let mut statements = Vec::new();
        // The statement that never comes to its end, if there is one.
        let mut end = None;
        // The first code behind that.
        let mut unreachable = None;
        for (index, statement) in block.statements.iter().enumerate() {
            let after = block.statements.get(index + 1);
            let next = match (after, &block.value) {
                (Some(after), _) => Some(after.span),
                (None, Some(value)) => Some(value.span),
                (None, None) => None,
            };
            let next = next
                .map(|span| Span::new(span.start, span.start + 1))
                .filter(|&span| starts_like_a_rest(self.code(span)));
            let Some(statement) = self.statement(statement, next) else {
                continue;
            };
            match end {
                Some(_) => unreachable = unreachable.or(Some(statement.span)),
                None => end = never_ends(&statement),
            }
            statements.push(statement);
        }
        if let (Some(_), Some(value)) = (end, &block.value) {
            unreachable = unreachable.or(Some(value.span));
        }
        if let (Some(end), Some(span)) = (end, unreachable) {
            self.unreachable(span, end);
        }
        let drops = want.is_some_and(|want| want.drops_values(self));
        let value = match (&block.value, want) {
            (Some(value), Some(want)) if drops => {
                let value = self.unused_value(value, Some(&want.why), Place::End);
                let statement = Stmt {
                    span: value.span,
                    kind: StmtKind::Expr(value),
                };
                end = end.or(never_ends(&statement));
                statements.push(statement);
                None
            }
            // If nothing gets here, it doesn't matter which type it has.
            (Some(value), _) if end.is_some() => Some(Box::new(self.expr(value, None))),
            (Some(value), _) => Some(Box::new(self.expr(value, want))),
            (None, _) => None,
        };
        let ty = match &value {
            _ if end.is_some() => Type::Never,
            Some(value) => value.ty.clone(),
            None if drops => Type::Unit,
            None => self.no_value(block, want),
        };
        Block {
            statements,
            value,
            ty,
            span: block.span,
        }
    }

    /// The type of a block that ends without a value.
    fn no_value(&mut self, block: &ast::Block, want: Option<&Want>) -> Type {
        let Some(want) = want else {
            return Type::Unit;
        };
        if self
            .unknowns
            .unify(&Type::Unit, &want.ty, block.span)
            .is_ok()
        {
            return Type::Unit;
        }
        // A statement that the parser didn't understand could be the value.
        let last = block.statements.last().map(|statement| &statement.kind);
        if !matches!(last, Some(ast::StmtKind::Error)) {
            let end = Span::new(block.span.end.saturating_sub(1), block.span.end);
            let wanted = self.globals.one(&self.unknowns.fill(&want.ty));
            let error = errors::ends_without_value(end, &wanted);
            self.reports.add(match want.why.span {
                Some(span) => error.with_label(span, want.why.text.as_str()),
                None => error.with_explanation(want.why.text.as_str()),
            });
        }
        Type::Error
    }

    /// Checks a statement. `None` if the parser didn't understand it. `next`
    /// is there if the next line looks like a part of this one.
    fn statement(&mut self, statement: &ast::Stmt, next: Option<Span>) -> Option<Stmt> {
        let kind = match &statement.kind {
            ast::StmtKind::Let {
                mutable,
                name,
                ty,
                value,
            } => {
                let start = statement.span.start;
                let kind = match mutable {
                    true => VariableKind::Var(Span::new(start, start + "var".len())),
                    false => VariableKind::Let(Span::new(start, start + "let".len())),
                };
                self.let_statement(kind, name, ty.as_ref(), value)
            }
            ast::StmtKind::Assign { target, op, value } => self.assignment(target, *op, value)?,
            ast::StmtKind::Expr(value) => {
                StmtKind::Expr(self.unused_value(value, None, Place::Statement { next }))
            }
            ast::StmtKind::Error => {
                // It may have declared something.
                self.lost.extend(words(self.source, statement.span));
                return None;
            }
            ast::StmtKind::While { condition, body } => self.while_loop(condition, body),
            ast::StmtKind::For {
                names,
                iterable,
                body,
            } => self.for_loop(names, iterable, body),
        };
        Some(Stmt {
            kind,
            span: statement.span,
        })
    }

    fn let_statement(
        &mut self,
        kind: VariableKind,
        name: &Binding,
        ty: Option<&ast::Type>,
        value: &ast::Expr,
    ) -> StmtKind {
        let want = ty.map(|ty| {
            let wanted = self.globals.read_type(ty, &mut self.reports);
            let text = format!("the type {} is written here", self.globals.show(&wanted));
            let why = Why::new(ty.span, text);
            Want {
                why: match name {
                    Binding::Name(name) => why.decided_by(Decider::Written {
                        name: name.text.clone(),
                        ty: wanted.clone(),
                    }),
                    Binding::Ignore(_) => why,
                },
                ty: wanted,
            }
        });
        // The name is not there yet, so `let x = x` means an `x` from outside.
        let before = self.naming.take();
        if let (Binding::Name(name), ast::ExprKind::Closure { .. }) = (name, &value.kind) {
            self.naming = Some(name.text.clone());
        }
        let value = self.expr(value, want.as_ref());
        self.naming = before;
        // If a type is written, it counts, even if the value doesn't fit.
        let ty = want.map_or_else(|| value.ty.clone(), |want| want.ty);
        let local = self.bind(name, ty, kind);
        StmtKind::Let { local, value }
    }

    /// Makes a variable, unless the name is `_`.
    pub(super) fn bind(&mut self, name: &Binding, ty: Type, kind: VariableKind) -> Option<LocalId> {
        let Binding::Name(name) = name else {
            return None;
        };
        self.declare(name, Variable::new(&name.text, name.span, ty, kind))
    }
}

/// If the code after this statement can't be reached, the code that is the
/// reason, and what to say about it.
fn never_ends(statement: &Stmt) -> Option<(Span, &'static str)> {
    let span = statement.span;
    match &statement.kind {
        StmtKind::Let { value, .. } | StmtKind::Expr(value) if value.ty == Type::Never => {
            Some((span, "because this never goes on to the next line"))
        }
        StmtKind::While {
            never_ends: true,
            condition,
            ..
        } => Some((
            Span::new(span.start, condition.span.end),
            "because this loop has no `break`, so it never ends",
        )),
        _ => None,
    }
}
