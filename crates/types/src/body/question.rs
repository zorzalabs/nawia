//! The `?` operator.

use nawia_diagnostics::{Diagnostic, Edit, Span};
use nawia_syntax::ast;

use super::Body;
use crate::infer::Origin;
use crate::tree::{Expr, ExprKind};
use crate::{Type, errors};

impl Body<'_> {
    /// `value?`
    pub(super) fn question(&mut self, value: &ast::Expr, span: Span) -> Expr {
        let value = self.expr(value, None);
        // Only the `?` itself.
        let mark = Span::new(span.end.saturating_sub(1), span.end);
        let ty = self.look(&value.ty);
        let result = self.frame().result.ty.clone();
        let result = self.look(&result);
        let inside = match (&ty, &result) {
            (Type::Error | Type::Never, _) => None,
            (Type::Unknown(_), _) => {
                self.need_type(&ty);
                None
            }
            // The rest can still be right, so go on with the type inside.
            (Type::Option(inside) | Type::Result(inside, _), Type::Error)
            | (Type::Option(inside), Type::Option(_)) => Some(inside),
            (Type::Option(inside), Type::Unknown(_)) => {
                let other = self.unknowns.fresh(Origin::Value, span);
                let wanted = Type::Option(Box::new(other));
                let _ = self.unknowns.unify(&result, &wanted, span);
                Some(inside)
            }
            (Type::Result(inside, error), Type::Unknown(_)) => {
                let other = self.unknowns.fresh(Origin::ValueOfErr, span);
                let wanted = Type::Result(Box::new(other), error.clone());
                let _ = self.unknowns.unify(&result, &wanted, span);
                Some(inside)
            }
            (Type::Result(inside, found), Type::Result(_, wanted)) => {
                if self.unknowns.unify(found, wanted, span).is_err() {
                    self.report_other_error(found, wanted, mark);
                }
                Some(inside)
            }
            (Type::Option(inside), Type::Result(_, error)) => {
                self.report_option_in_result(&ty, &result, error, mark);
                Some(inside)
            }
            (Type::Result(inside, _), Type::Option(_)) => {
                let error = self.mixed(&ty, &result, mark);
                self.reports.add(error.with_fix(
                    "turn the Result into an Option. This drops the error",
                    vec![Edit::new(Span::at(mark.start), ".ok()")],
                ));
                Some(inside)
            }
            (Type::Option(inside) | Type::Result(inside, _), _) => {
                self.report_no_way_out(&ty, &result, mark);
                Some(inside)
            }
            _ => {
                let one = self.globals.one(&self.unknowns.fill(&ty));
                let error = errors::question_on_other(mark, &one);
                self.reports
                    .add(error.with_label(value.span, format!("this is {one}")));
                // Without the `?` the value is what it is.
                return value;
            }
        };
        let Some(inside) = inside else {
            return self.error(span);
        };
        Expr {
            ty: (**inside).clone(),
            kind: ExprKind::Try(Box::new(value)),
            span,
        }
    }

    /// Shows the type that the function around it returns.
    fn with_result(&mut self, error: Diagnostic) -> Diagnostic {
        let is_closure = self.frames.len() > 1;
        let why = self.frame().result.why.clone();
        match why.span {
            Some(span) => error.with_label(span, why.text),
            None if is_closure => error.with_explanation(
                "Inside of a closure, `?` returns from the closure, and not from the function \
                 around it.",
            ),
            None => error,
        }
    }

    fn mixed(&mut self, found: &Type, result: &Type, mark: Span) -> Diagnostic {
        let found = self.globals.one(&self.unknowns.fill(found));
        let result = self.globals.one(&self.unknowns.fill(result));
        self.with_result(errors::mixed_question(mark, &found, &result))
    }

    fn report_option_in_result(&mut self, found: &Type, result: &Type, error: &Type, mark: Span) {
        let mixed = self.mixed(found, result, mark);
        let message = "say which error it is if there is no value";
        self.reports.add(match self.look(error) {
            Type::String => mixed.with_fix(
                message,
                vec![Edit::new(
                    Span::at(mark.start),
                    ".ok_or(\"there is no value\")",
                )],
            ),
            _ => mixed.with_help(format!("{message}: `value.ok_or(error)?`")),
        });
    }

    fn report_other_error(&mut self, found: &Type, wanted: &Type, mark: Span) {
        let found = self.globals.one(&self.unknowns.fill(found));
        let wanted = self.globals.one(&self.unknowns.fill(wanted));
        let error = self.with_result(errors::other_error(mark, &found, &wanted));
        self.reports.add(
            error.with_help("turn one error into the other: `value.map_err(fn(error) { ... })?`"),
        );
    }

    /// The function returns neither an `Option` nor a `Result`.
    fn report_no_way_out(&mut self, found: &Type, result: &Type, mark: Span) {
        let is_closure = self.frames.len() > 1;
        let found = self.unknowns.fill(found);
        let result = self.unknowns.fill(result);
        let error = errors::no_way_out(mark, &self.globals.one(&found), &self.globals.one(&result));
        let error = self.with_result(error);
        let around = match is_closure {
            true => "the closure",
            false => "the function",
        };
        let example = match &found {
            Type::Option(_) => Type::Option(Box::new(result)),
            Type::Result(_, error) => Type::Result(Box::new(result), error.clone()),
            _ => unreachable!("other types have their own message"),
        };
        // What a closure returns can be fixed by the call that it is in, and
        // `main` can't return an Option.
        let result = self.frame().result.why.span;
        let is_main = result.is_some_and(|span| self.code(span) == "main");
        let can_change = result.is_some() && !(is_main && matches!(found, Type::Option(_)));
        let mut help = "handle it here with `match` or `unwrap_or`".to_string();
        if can_change {
            let example = self.globals.one(&example);
            help.push_str(&format!(", or let {around} return {example}"));
        }
        self.reports.add(error.with_help(help));
    }
}
