//! The last step for a function: fills in the types that were worked out, and
//! asks for those that nothing decided.

use std::rc::Rc;

use nawia_diagnostics::Span;

use super::{Body, VariableKind};
use crate::infer::Origin;
use crate::tree::{Arm, Block, Expr, ExprKind, Local, Place, StepKind, Stmt, StmtKind};
use crate::{Type, errors};

impl Body<'_> {
    pub(super) fn finish_locals(&mut self) -> Vec<Local> {
        let variables = std::mem::take(&mut self.variables);
        (variables.into_iter())
            .map(|mut variable| {
                self.finish_type(&mut variable.ty, variable.span);
                Local {
                    name: variable.name,
                    span: variable.span,
                    ty: variable.ty,
                    is_mutable: matches!(variable.kind, VariableKind::Var(_)),
                    is_captured: variable.is_captured,
                }
            })
            .collect()
    }

    pub(super) fn finish_type(&mut self, ty: &mut Type, span: Span) {
        // Numbers and the like are the most common, and have nothing to fill.
        if !matches!(ty, Type::Unknown(_)) && ty.parts().is_empty() {
            return;
        }
        *ty = self.unknowns.fill(ty);
        let mut parts = vec![&*ty];
        while let Some(part) = parts.pop() {
            let Type::Unknown(_) = part else {
                if *part == Type::Error && !self.has_errors() {
                    self.reports.add(errors::endless_type(span));
                }
                parts.extend(part.parts());
                continue;
            };
            // An error further up may be the reason why nothing decided it.
            // Asking for a type would only distract from it.
            if !self.has_errors() {
                let part = part.clone();
                self.report_undecided(&part);
            }
            *ty = Type::Error;
            return;
        }
    }

    /// Asks the reader to write down a type that nothing decides.
    pub(super) fn report_undecided(&mut self, ty: &Type) {
        let &Type::Unknown(id) = ty else {
            return;
        };
        let (origin, span) = self.unknowns.origin(id);
        self.reports.add(match origin {
            Origin::Items => errors::unknown_items(span),
            Origin::Entries => errors::unknown_entries(span),
            Origin::Value => errors::unknown_value(span),
            Origin::ErrorOfOk => errors::unknown_error(span),
            Origin::ValueOfErr => errors::unknown_ok(span),
            Origin::Other | Origin::Nothing => errors::unknown_other(span),
        });
    }

    pub(super) fn finish_block(&mut self, block: &mut Block) {
        self.finish_type(&mut block.ty, block.span);
        for statement in &mut block.statements {
            self.finish_statement(statement);
        }
        if let Some(value) = &mut block.value {
            self.finish_expr(value);
        }
    }

    fn finish_statement(&mut self, statement: &mut Stmt) {
        match &mut statement.kind {
            StmtKind::Let { value, .. } | StmtKind::Expr(value) => self.finish_expr(value),
            StmtKind::Assign { place, value, .. } => {
                self.finish_place(place);
                self.finish_expr(value);
            }
            StmtKind::While {
                condition, body, ..
            } => {
                self.finish_expr(condition);
                self.finish_block(body);
            }
            StmtKind::ForRange {
                start, end, body, ..
            } => {
                self.finish_expr(start);
                self.finish_expr(end);
                self.finish_block(body);
            }
            StmtKind::For { array, body, .. } => {
                self.finish_expr(array);
                self.finish_block(body);
            }
        }
    }

    fn finish_place(&mut self, place: &mut Place) {
        self.finish_type(&mut place.ty, place.span);
        for step in &mut place.steps {
            self.finish_type(&mut step.ty, step.span);
            if let StepKind::Index(index) | StepKind::Key(index) = &mut step.kind {
                self.finish_expr(index);
            }
        }
    }

    pub(super) fn finish_expr(&mut self, expr: &mut Expr) {
        self.finish_type(&mut expr.ty, expr.span);
        match &mut expr.kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::String(_)
            | ExprKind::Unit
            | ExprKind::Local(_)
            | ExprKind::Constant(_)
            | ExprKind::Function(_)
            | ExprKind::VariantFunction(_)
            | ExprKind::BuiltIn(_)
            | ExprKind::Return(None)
            | ExprKind::Break
            | ExprKind::Continue => {}
            ExprKind::Interpolation(parts)
            | ExprKind::Array(parts)
            | ExprKind::Variant { values: parts, .. }
            | ExprKind::CallFunction { args: parts, .. }
            | ExprKind::CallBuiltIn { args: parts, .. } => {
                for part in parts {
                    self.finish_expr(part);
                }
            }
            ExprKind::Struct(fields) => {
                for (_, value) in fields {
                    self.finish_expr(value);
                }
            }
            ExprKind::Map(entries) => {
                for (key, value) in entries {
                    self.finish_expr(key);
                    self.finish_expr(value);
                }
            }
            ExprKind::Negate(value)
            | ExprKind::Not(value)
            | ExprKind::Field { base: value, .. }
            | ExprKind::Try(value)
            | ExprKind::Return(Some(value)) => self.finish_expr(value),
            ExprKind::Binary { left, right, .. } => {
                self.finish_expr(left);
                self.finish_expr(right);
            }
            ExprKind::ChangeInPlace { place, args, .. } => {
                self.finish_place(place);
                for arg in args {
                    self.finish_expr(arg);
                }
            }
            ExprKind::CallMethod {
                receiver: callee,
                args,
                ..
            }
            | ExprKind::CallValue { callee, args } => {
                self.finish_expr(callee);
                for arg in args {
                    self.finish_expr(arg);
                }
            }
            ExprKind::Index { base, index } => {
                self.finish_expr(base);
                self.finish_expr(index);
            }
            ExprKind::Block(block) => self.finish_block(block),
            ExprKind::Closure(closure) => self.finish_block(&mut Rc::make_mut(closure).body),
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => {
                self.finish_expr(condition);
                self.finish_block(then);
                if let Some(otherwise) = otherwise {
                    self.finish_expr(otherwise);
                }
            }
            ExprKind::Match { subject, arms } => {
                self.finish_expr(subject);
                for Arm { guard, body, .. } in arms {
                    if let Some(guard) = guard {
                        self.finish_expr(guard);
                    }
                    self.finish_expr(body);
                }
            }
        }
    }
}
