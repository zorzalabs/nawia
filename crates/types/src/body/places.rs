//! Things that can get a new value: a `var`, or a part of one.

use nawia_diagnostics::{Edit, Span};
use nawia_syntax::ast;

use super::operators::Side;
use super::{Body, Decider, VariableKind, Want, Why};
use crate::built_in::BuiltIn;
use crate::tree::{Place, StepKind, StmtKind};
use crate::{Type, errors};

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
        // For a field, its declaration says which type it has.
        let declared = self.declaration(&place);
        let one = self.globals.one(&self.unknowns.fill(&place.ty));
        let want = Want {
            ty: place.ty.clone(),
            why: Why::new(declared, format!("`{}` is {one}", self.code(place.span))).decided_by(
                Decider::Variable {
                    code: self.code(place.span).to_string(),
                    ty: place.ty.clone(),
                    is_whole: place.steps.is_empty(),
                },
            ),
        };
        let value = self.expr(value, Some(&want));
        Some(StmtKind::Assign { place, op, value })
    }

    /// Where the type of a place was decided.
    fn declaration(&self, place: &Place) -> Span {
        let variable = &self.variables[place.local.0];
        let mut span = variable.span;
        let mut ty = self.look(&variable.ty);
        for step in &place.steps {
            if let (StepKind::Field(index), Type::Struct(id)) = (&step.kind, &ty) {
                span = self.globals.structs[id.0].fields[*index].span;
            }
            ty = self.look(&step.ty);
        }
        span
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
                self.capture(local);
                self.change_of_variable(local.0, span);
                self.note_variable(span, local);
                Some(Place {
                    local,
                    steps: Vec::new(),
                    ty: self.variables[local.0].ty.clone(),
                    span,
                })
            }
            ast::ExprKind::Field { base, name } => {
                let mut place = self.place(base)?;
                if self.cursor_after_dot(&name.text, &place.ty, place.span) {
                    return None;
                }
                if let Type::MapEntry(..) = self.look(&place.ty) {
                    self.reports.add(errors::entry_change(span));
                    return None;
                }
                let (kind, ty) = self.field_step(&place.ty, name)?;
                place.add(kind, ty, span);
                Some(place)
            }
            ast::ExprKind::Index { base, index } => {
                let Some(mut place) = self.place(base) else {
                    self.expr(index, None);
                    return None;
                };
                let is_map = matches!(self.look(&place.ty), Type::Map(..));
                let (index, ty) = self.item(&place.ty, place.span, index)?;
                let kind = match is_map {
                    true => StepKind::Key(index),
                    false => StepKind::Index(index),
                };
                place.add(kind, ty, span);
                Some(place)
            }
            _ => {
                self.expr(target, None);
                None
            }
        }
    }

    /// Reports a change of something that can't change.
    pub(super) fn change_of_variable(&mut self, index: usize, span: Span) {
        let variable = &self.variables[index];
        let name = variable.name.as_str();
        let error = match variable.kind {
            VariableKind::Var(_) => {
                self.variables[index].is_changed = true;
                return;
            }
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
            VariableKind::Pattern | VariableKind::ShortField => {
                errors::change_of_pattern(name, span, variable.span)
            }
            VariableKind::Param => errors::change_of_param(name, span, variable.span),
        };
        self.reports.join(format!("variable {index}"), error);
    }

    fn change_of_global(&mut self, name: &str, span: Span) {
        let is_known = self.globals.values.contains_key(name) || BuiltIn::called(name).is_some();
        if self.globals.is_session && self.globals.is_constant(name) {
            let error = errors::change_of_session_let(name, span);
            return self.reports.join(name, error);
        }
        match is_known {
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
