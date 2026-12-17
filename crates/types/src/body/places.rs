//! Things that can get a new value: a `var`, or a part of one.

use nawia_diagnostics::{Edit, Span};
use nawia_syntax::ast;

use super::operators::Side;
use super::{Body, VariableKind, Want, Why};
use crate::errors;
use crate::tree::{Place, StmtKind};

impl Body<'_> {
    pub(super) fn assignment(
        &mut self,
        target: &ast::Expr,
        op: Option<ast::BinaryOp>,
        value: &ast::Expr,
    ) -> Option<StmtKind> {
        let Some(place) = self.place(target) else {
            self.expr(value, None);
            return None;
        };
        if let Some(op) = op {
            let value = self.expr(value, None);
            // The operator stands between the two.
            let gap = Span::new(target.span.end, value.span.start.max(target.span.end));
            let before = self.code(gap);
            let start = gap.start + (before.len() - before.trim_start().len());
            let op_span = Span::new(start, start + before.trim().len());
            let side = Side {
                ty: &place.ty,
                span: place.span,
                value: None,
            };
            self.operator(op, op_span, side, Side::of(&value));
            let op = Some(op);
            return Some(StmtKind::Assign { place, op, value });
        }
        let variable = &self.variables[place.local.0];
        let one = self.globals.one(&self.unknowns.fill(&place.ty));
        let want = Want {
            ty: place.ty.clone(),
            why: Why::new(
                variable.span,
                format!("`{}` is {one}", self.code(place.span)),
            ),
        };
        let value = self.expr(value, Some(&want));
        Some(StmtKind::Assign { place, op, value })
    }

    /// Finds out which variable changes, and checks that it may. `None` if
    /// there is a mistake, which is then reported.
    pub(super) fn place(&mut self, target: &ast::Expr) -> Option<Place> {
        let span = target.span;
        match &target.kind {
            ast::ExprKind::Name(name) => {
                let Some(local) = self.find_variable(name) else {
                    self.change_of_global(name, span);
                    return None;
                };
                self.change_of_variable(local.0, span);
                Some(Place {
                    local,
                    steps: Vec::new(),
                    ty: self.variables[local.0].ty.clone(),
                    span,
                })
            }
            _ => {
                self.expr(target, None);
                None
            }
        }
    }

    /// Reports a change of something that can't change.
    fn change_of_variable(&mut self, index: usize, span: Span) {
        let variable = &self.variables[index];
        let name = variable.name.as_str();
        let error = match variable.kind {
            VariableKind::Var => return,
            VariableKind::Let(keyword) => {
                let error = errors::change_of_let(name, span, variable.span);
                // It could be a `const`, which is reported already.
                match self.code(keyword) {
                    "let" => error.with_fix(
                        "to let it change, write `var`",
                        vec![Edit::new(keyword, "var")],
                    ),
                    _ => error,
                }
            }
            VariableKind::Loop => errors::change_of_loop(name, span, variable.span),
            VariableKind::Param => errors::change_of_param(name, span, variable.span),
        };
        self.reports.join(format!("variable {index}"), error);
    }

    fn change_of_global(&mut self, name: &str, span: Span) {
        match self.globals.values.contains_key(name) {
            true => self
                .reports
                .join(name, errors::change_of_global(name, span)),
            false => {
                // `total = 0` in a language where that makes a variable.
                self.report_unknown_name(name, span);
            }
        }
    }
}
