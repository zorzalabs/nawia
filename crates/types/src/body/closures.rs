//! Closures, and the variables that they use from outside.

use std::collections::HashMap;
use std::rc::Rc;

use nawia_diagnostics::Span;
use nawia_syntax::ast::{self, Name};

use super::{Body, Decider, Frame, Variable, VariableKind, Want, Why};
use crate::infer::Origin;
use crate::tree::{Closure, Expr, ExprKind};
use crate::{LocalId, Type, errors};

impl Body<'_> {
    /// `fn(x) { x + 1 }`
    pub(super) fn closure(
        &mut self,
        params: &[(Name, Option<ast::Type>)],
        result: Option<&ast::Type>,
        body: &ast::Block,
        want: Option<&Want>,
        span: Span,
    ) -> Expr {
        let wanted = want.map(|want| self.look(&want.ty));
        let (wanted_params, wanted_result) = match &wanted {
            Some(Type::Function(params, result)) => (Some(params), Some(&**result)),
            _ => (None, None),
        };
        // If the context needs something else than a function, that is the
        // mistake, and not the missing types of the parameters.
        let is_lost = wanted
            .as_ref()
            .is_some_and(|ty| !matches!(ty, Type::Function(..) | Type::Unknown(_)));
        let has_wrong_count = wanted_params.is_some_and(|wanted| wanted.len() != params.len());
        if let Some(wanted) = wanted_params.filter(|_| has_wrong_count) {
            let head = Span::new(span.start, body.span.start);
            let head = Span::new(head.start, head.start + self.code(head).trim_end().len());
            let error = errors::closure_count(head, wanted.len(), params.len());
            self.reports.add(match want.map(|want| &want.why) {
                Some(Why {
                    span: Some(span),
                    text,
                    ..
                }) => error.with_label(*span, text.as_str()),
                Some(Why {
                    span: None, text, ..
                }) => error.with_explanation(text.as_str()),
                None => error,
            });
        }

        self.frames.push(Frame {
            result: Want {
                ty: Type::Error,
                why: Why::general(""),
            },
            loops: Vec::new(),
            first_variable: self.variables.len(),
            captures: Vec::new(),
        });
        self.scopes.push(HashMap::new());
        let mut types = Vec::new();
        let mut has_wrong_type = false;
        let mut locals = Vec::new();
        for (index, (name, ty)) in params.iter().enumerate() {
            let wanted = wanted_params.and_then(|wanted| wanted.get(index));
            let ty = match (ty, wanted) {
                (Some(ty), wanted) => {
                    let written = self.globals.read_type(ty, &mut self.reports);
                    if let (Some(wanted), Some(want), false) = (wanted, want, has_wrong_count) {
                        let want = Want {
                            ty: wanted.clone(),
                            why: want.why.clone().decided_by(Decider::ClosureParam),
                        };
                        has_wrong_type |= !self.fit_type(&written, ty.span, &want);
                    }
                    written
                }
                (None, Some(wanted)) if !has_wrong_count => wanted.clone(),
                (None, _) => {
                    if !has_wrong_count && !is_lost && !name.is_missing() {
                        self.reports
                            .add(errors::untyped_param(name.span, &name.text));
                    }
                    Type::Error
                }
            };
            types.push(ty.clone());
            let variable = Variable::new(&name.text, name.span, ty, VariableKind::Param);
            locals.extend(self.declare(name, variable));
        }

        let result = match (result, wanted_result, want) {
            (Some(result), ..) => {
                let ty = self.globals.read_type(result, &mut self.reports);
                let one = self.globals.one(&ty);
                Want {
                    ty,
                    why: Why::new(result.span, format!("the closure says it returns {one}")),
                }
            }
            (None, Some(wanted), Some(want)) => Want {
                ty: wanted.clone(),
                why: want.why.clone(),
            },
            _ => Want {
                ty: self.unknowns.fresh(Origin::Other, span),
                why: Why::general("All results of a closure have the same type.")
                    .decided_by(Decider::ClosureResults),
            },
        };
        self.frame().result = result.clone();
        let body = self.block_here(body, Some(&result));
        // A closure that never returns fits everywhere, so nothing decides it.
        if body.ty.is_settled() && matches!(self.look(&result.ty), Type::Unknown(_)) {
            let ty = match body.ty {
                Type::Error => Type::Error,
                _ => Type::Unit,
            };
            let _ = self.unknowns.unify(&result.ty, &ty, span);
        }
        self.scopes.pop();
        let frame = self.frames.pop().expect("it was added above");

        Expr {
            kind: ExprKind::Closure(Rc::new(Closure {
                params: locals,
                captures: frame.captures,
                body,
            })),
            ty: match has_wrong_count || has_wrong_type {
                true => Type::Error,
                false => Type::Function(types, Box::new(result.ty)),
            },
            span,
        }
    }

    /// Takes note that the current code uses a variable. If it was declared
    /// outside of the current closure, the closure captures it, and so do all
    /// closures in between.
    pub(super) fn capture(&mut self, id: LocalId) {
        for frame in self.frames.iter_mut().rev() {
            // The numbers of variables only go up, so a smaller one was there
            // before the closure.
            if id.0 >= frame.first_variable {
                break;
            }
            self.variables[id.0].is_captured = true;
            if !frame.captures.contains(&id) {
                frame.captures.push(id);
            }
        }
    }
}
