//! Calls.

use nawia_diagnostics::Span;
use nawia_syntax::ast;

use super::{Body, Decider, Want, Why};
use crate::built_in::BuiltIn;
use crate::declarations::TO_STRING;
use crate::notes::What;
use crate::tree::{Expr, ExprKind};
use crate::{FunctionId, Type, errors};

/// What is called, for messages.
#[derive(Debug, Clone)]
pub(super) struct Callee {
    /// The name in quotes, or "this function".
    pub name: String,
    /// Where it is declared, if the program declares it.
    pub declared: Option<Span>,
    /// What each value is called, as far as they have names.
    pub params: Vec<String>,
}

impl Body<'_> {
    pub(super) fn call(
        &mut self,
        callee: &ast::Expr,
        args: &[ast::Expr],
        want: Option<&Want>,
        span: Span,
    ) -> Expr {
        match &callee.kind {
            ast::ExprKind::Variant { enum_name, name } => {
                let callee = (enum_name.as_ref(), name, callee.span);
                self.variant_call(callee, args, want, span)
            }
            ast::ExprKind::Name(name)
                if self.find_variable(name).is_none() && !self.globals.is_constant(name) =>
            {
                if name == TO_STRING
                    && let Some(call) = self.call_to_string(callee.span, args, span)
                {
                    return call;
                }
                match self.globals.function_called(name) {
                    Some(id) => {
                        self.note(callee.span, What::Function(id));
                        self.call_function(id, args, span)
                    }
                    None => {
                        if let Some(function) = BuiltIn::called(name) {
                            self.note(callee.span, What::BuiltIn(function));
                            return self.call_built_in(function, None, args, callee.span, span);
                        }
                        let values: Vec<Expr> =
                            args.iter().map(|arg| self.expr(arg, None)).collect();
                        if !self.method_as_function(name, callee.span, args, &values, span) {
                            self.report_unknown_name(name, callee.span);
                        }
                        self.error(span)
                    }
                }
            }
            ast::ExprKind::Field { base, name } => self.dot_call(base, name, args, span),
            _ => {
                let callee = self.expr(callee, None);
                self.call_value(callee, args, span)
            }
        }
    }

    /// Looks at the values of a call that is wrong for another reason.
    pub(super) fn broken_call(&mut self, args: &[ast::Expr], span: Span) -> Expr {
        for arg in args {
            self.expr(arg, None);
        }
        self.error(span)
    }

    fn call_function(&mut self, id: FunctionId, args: &[ast::Expr], span: Span) -> Expr {
        let args = self.function_args(id, None, args, span);
        Expr {
            kind: ExprKind::CallFunction { function: id, args },
            ty: self.globals.functions[id.0].result.clone(),
            span,
        }
    }

    /// Checks what a function of the program gets. `first` is the value before
    /// the dot in `first.function(args)`.
    pub(super) fn function_args(
        &mut self,
        id: FunctionId,
        first: Option<Expr>,
        args: &[ast::Expr],
        span: Span,
    ) -> Vec<Expr> {
        let globals = self.globals;
        let signature = &globals.functions[id.0];
        let wants: Vec<Want> = (signature.params.iter())
            .map(|param| {
                let one = globals.one(&param.ty);
                let text = format!("`{}` takes {one} here", signature.name);
                Want {
                    ty: param.ty.clone(),
                    why: Why::new(param.ty_span, text).decided_by(Decider::Param {
                        function: signature.name.clone(),
                        name: param.name.clone(),
                        ty: param.ty.clone(),
                    }),
                }
            })
            .collect();
        let callee = Callee {
            name: format!("`{}`", signature.name),
            declared: Some(signature.span),
            params: (signature.params.iter())
                .map(|param| format!("`{}` ({})", param.name, globals.one(&param.ty)))
                .collect(),
        };
        let skipped = usize::from(first.is_some());
        let mut values: Vec<Expr> = first.into_iter().collect();
        values.extend(self.args(&callee, &wants[skipped..], skipped, args, span));
        values
    }

    /// Calls a function that is a value.
    pub(super) fn call_value(&mut self, callee: Expr, args: &[ast::Expr], span: Span) -> Expr {
        let (params, result) = match self.look(&callee.ty) {
            Type::Function(params, result) => (params, *result),
            ty => {
                if matches!(ty, Type::Unknown(_)) {
                    self.need_type(&ty);
                } else if !ty.is_settled() {
                    let one = self.globals.one(&self.unknowns.fill(&ty));
                    let mut error = errors::not_a_function(callee.span, &one);
                    if let ExprKind::Local(id) = callee.kind {
                        let variable = &self.variables[id.0];
                        error = error.with_label(variable.span, "it is declared here");
                        if self.globals.function_called(&variable.name).is_some() {
                            error = error.with_explanation(format!(
                                "There is also a function called `{0}`, but the variable hides \
                                 it. Give one of them another name.",
                                variable.name
                            ));
                        }
                    }
                    self.reports.add(error);
                }
                return self.broken_call(args, span);
            }
        };
        let name = match callee.kind {
            ExprKind::Local(id) => format!("`{}`", self.variables[id.0].name),
            ExprKind::Field { .. } => format!("`{}`", self.code(callee.span)),
            _ => "this function".to_string(),
        };
        let wants: Vec<Want> = (params.iter())
            .map(|param| {
                let one = self.globals.one(&self.unknowns.fill(param));
                Want {
                    ty: param.clone(),
                    why: Why::new(callee.span, format!("{name} takes {one} here")),
                }
            })
            .collect();
        let of_callee = Callee {
            name,
            declared: None,
            params: Vec::new(),
        };
        let args = self.args(&of_callee, &wants, 0, args, span);
        Expr {
            kind: ExprKind::CallValue {
                callee: Box::new(callee),
                args,
            },
            ty: result,
            span,
        }
    }

    /// Compares the values in a call with the parameters. `skipped` is how
    /// many parameters have their value already, because of a dot call.
    pub(super) fn args(
        &mut self,
        callee: &Callee,
        params: &[Want],
        skipped: usize,
        args: &[ast::Expr],
        span: Span,
    ) -> Vec<Expr> {
        if params.len() == args.len() {
            let pairs = args.iter().zip(params);
            return pairs
                .map(|(arg, want)| self.expr(arg, Some(want)))
                .collect();
        }
        // Nobody knows which one is missing or too much, so the types can't be
        // compared.
        let values = args.iter().map(|arg| self.expr(arg, None)).collect();
        let extra = args.get(params.len()..).unwrap_or_default();
        let place = match (extra.first(), extra.last()) {
            (Some(first), Some(last)) => first.span.to(last.span),
            _ => Span::new(span.end.saturating_sub(1), span.end),
        };
        // Without names for the values, their types say what is missing.
        fn is_known(ty: &Type) -> bool {
            !matches!(ty, Type::Unknown(_) | Type::Error) && ty.parts().into_iter().all(is_known)
        }
        let types: Vec<Type> = (params.get(args.len()..).unwrap_or_default().iter())
            .map(|want| self.unknowns.fill(&want.ty))
            .collect();
        let types: Vec<String> = match types.iter().all(is_known) {
            true => types.iter().map(|ty| self.globals.one(ty)).collect(),
            false => Vec::new(),
        };
        let missing = match callee.params.is_empty() {
            true => &types[..],
            false => callee
                .params
                .get(skipped + args.len()..)
                .unwrap_or_default(),
        };
        let error = errors::wrong_count(&callee.name, place, params.len(), args.len(), missing);
        self.reports.add(match callee.declared {
            Some(declared) => error.with_label(declared, "it is declared here"),
            None => error,
        });
        values
    }
}
