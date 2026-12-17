//! Warnings about variables that nobody uses, and code that never runs.

use nawia_diagnostics::{Edit, Span};

use super::{Body, VariableKind};
use crate::errors;

impl Body<'_> {
    pub(super) fn check_variables(&mut self) {
        for (index, variable) in self.variables.iter().enumerate() {
            let is_twin = variable.twin_of.is_some();
            // A name with `_` at the start is unused on purpose.
            if is_twin || variable.name.starts_with('_') {
                continue;
            }
            let (name, span) = (variable.name.as_str(), variable.span);
            if variable.is_used {
                if let (VariableKind::Var(keyword), false) = (variable.kind, variable.is_changed) {
                    self.reports.add(errors::never_changes(name, span, keyword));
                }
                continue;
            }
            // `A(x) | B(x)` has the name on both sides.
            let twins = self.variables.iter().filter(|v| v.twin_of == Some(index));
            let edits = ([variable].into_iter().chain(twins))
                .map(|variable| match variable.kind {
                    VariableKind::ShortField => Edit::new(Span::at(variable.span.end), ": _"),
                    _ => Edit::new(Span::at(variable.span.start), "_"),
                })
                .collect();
            let what = match variable.kind {
                VariableKind::Param => "parameter",
                _ => "variable",
            };
            let warning = errors::unused_variable(what, name, span, variable.is_changed);
            self.reports
                .add(warning.with_fix("if this is on purpose, say so", edits));
        }
    }

    /// `span` is the first code behind `end`, which never comes to its end for
    /// the reason in `why`.
    pub(super) fn unreachable(&mut self, span: Span, (end, why): (Span, &str)) {
        self.reports.add(errors::unreachable(span, end, why));
    }
}
