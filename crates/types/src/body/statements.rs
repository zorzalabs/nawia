//! Blocks and statements.

use std::collections::HashMap;

use nawia_diagnostics::Span;
use nawia_syntax::ast::{self, Binding};

use super::{Body, Variable, VariableKind, Want, Why};
use crate::declarations::words;
use crate::tree::{Block, Expr, Stmt, StmtKind};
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
        // Whether the code gets to this point at all.
        let mut is_reached = true;
        for statement in &block.statements {
            let Some(statement) = self.statement(statement) else {
                continue;
            };
            is_reached &= !never_ends(&statement);
            statements.push(statement);
        }
        let value = (block.value.as_ref()).map(|value| Box::new(self.expr(value, want)));
        let ty = match &value {
            _ if !is_reached => Type::Never,
            Some(value) => value.ty.clone(),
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

    /// Checks a statement. `None` if the parser didn't understand it.
    fn statement(&mut self, statement: &ast::Stmt) -> Option<Stmt> {
        let kind = match &statement.kind {
            ast::StmtKind::Let {
                mutable,
                name,
                ty,
                value,
            } => {
                let start = statement.span.start;
                let kind = match mutable {
                    true => VariableKind::Var,
                    false => VariableKind::Let(Span::new(start, start + "let".len())),
                };
                self.let_statement(kind, name, ty.as_ref(), value)
            }
            ast::StmtKind::Assign { target, op, value } => self.assignment(target, *op, value)?,
            ast::StmtKind::Expr(value) => StmtKind::Expr(self.expr(value, None)),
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
            Want {
                ty: wanted,
                why: Why::new(ty.span, text),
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
        let variable = Variable {
            name: name.text.clone(),
            span: name.span,
            ty,
            kind,
            is_captured: false,
        };
        self.declare(name, variable)
    }
}

/// Whether the code after this statement can't be reached.
fn never_ends(statement: &Stmt) -> bool {
    match &statement.kind {
        StmtKind::Let { value, .. } | StmtKind::Expr(value) => is_never(value),
        _ => false,
    }
}

fn is_never(value: &Expr) -> bool {
    value.ty == Type::Never
}
