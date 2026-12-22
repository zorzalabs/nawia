//! Local variables, and looking up names.

use nawia_diagnostics::Span;
use nawia_syntax::ast::Name;

use super::{Body, Variable};
use crate::built_in::BuiltIn;
use crate::declarations::Value;
use crate::notes::What;
use crate::tree::{Expr, ExprKind};
use crate::{LocalId, Type, errors};
use nawia_diagnostics::similar;

/// Names of functions in other languages, with ours.
fn foreign_value(name: &str) -> Option<&'static str> {
    Some(match name {
        "println" | "printf" | "puts" | "echo" | "log" | "write" => "print",
        "abort" | "throw" | "exit" => "panic",
        _ => return None,
    })
}

impl Body<'_> {
    pub(super) fn add_variable(&mut self, variable: Variable) -> LocalId {
        self.variables.push(variable);
        LocalId(self.variables.len() - 1)
    }

    /// Makes a variable that can be used from here to the end of the block.
    pub(super) fn declare(&mut self, name: &Name, variable: Variable) -> Option<LocalId> {
        if name.is_missing() {
            return None;
        }
        let id = self.add_variable(variable);
        self.note_variable(name.span, id);
        let scope = self.scopes.last_mut().expect("code is always in a scope");
        if let Some(&first) = scope.get(&name.text) {
            let first = self.variables[first.0].span;
            let error = errors::declared_twice("variables", &name.text, name.span, first);
            self.reports.add(error);
        }
        // The new one wins: the code below was probably written with it in mind.
        scope.insert(name.text.clone(), id);
        // `let Total = 1` is reported by the parser, which calls it `total`.
        let written = self.code(name.span);
        if written != name.text {
            let scope = self.scopes.last_mut().expect("code is always in a scope");
            scope.insert(written.to_string(), id);
        }
        Some(id)
    }

    pub(super) fn find_variable(&self, name: &str) -> Option<LocalId> {
        (self.scopes.iter().rev()).find_map(|scope| scope.get(name).copied())
    }

    /// A name as a value.
    pub(super) fn name(&mut self, name: &str, span: Span) -> Expr {
        let (kind, ty) = if let Some(id) = self.find_variable(name) {
            self.capture(id);
            self.variables[id.0].is_used = true;
            self.note_variable(span, id);
            (ExprKind::Local(id), self.variables[id.0].ty.clone())
        } else if let Some(value) = self.globals.values.get(name) {
            match *value {
                Value::Function(id) => {
                    let signature = &self.globals.functions[id.0];
                    let params = signature.params.iter().map(|param| param.ty.clone());
                    let result = Box::new(signature.result.clone());
                    let ty = Type::Function(params.collect(), result);
                    self.note(span, What::Function(id));
                    (ExprKind::Function(id), ty)
                }
                Value::Constant(id) => {
                    let ty = self.globals.constants[id.0].ty.clone();
                    self.note(span, What::Constant(id));
                    (ExprKind::Constant(id), ty)
                }
            }
        } else if let Some(function) = BuiltIn::called(name) {
            self.note(span, What::BuiltIn(function));
            return self.built_in_value(function, span);
        } else if name == "pi" {
            self.note(span, What::Pi);
            (ExprKind::Float(std::f64::consts::PI), Type::Float)
        } else {
            self.report_unknown_name(name, span);
            (ExprKind::Unit, Type::Error)
        };
        Expr { kind, ty, span }
    }

    pub(super) fn report_unknown_name(&mut self, name: &str, span: Span) {
        if self.cursor_at_name(name) {
            return;
        }
        let globals = self.globals;
        let is_explained = globals.lost.contains(name)
            || self.lost.contains(name)
            || globals.corrected.contains_key(name);
        if is_explained {
            return;
        }
        if self.naming.as_deref() == Some(name) {
            return self
                .reports
                .join(name, errors::closure_calls_itself(span, name));
        }
        // `circle` for `Circle`
        let mut variants = globals.variants.keys().map(String::as_str);
        let variant = variants.find(|variant| variant.eq_ignore_ascii_case(name));
        let locals = self.scopes.iter().flat_map(|scope| scope.keys());
        let names = (locals.chain(globals.values.keys())).map(String::as_str);
        let names = names.chain(BuiltIn::NAMES.iter().copied()).chain(["pi"]);
        // A misspelled keyword that stands alone looks like a name.
        let names = names.chain(["true", "false", "return", "break", "continue"]);
        let error = errors::unknown_name(span, name);
        if globals.session_variables.contains(name) {
            return self
                .reports
                .join(name, errors::session_variable(error, name));
        }
        let error = match foreign_value(name)
            .or(variant)
            .or_else(|| similar(name, names))
        {
            Some(better) => errors::did_you_mean(error, span, better),
            None => error.with_help(format!(
                "if it is new, declare it first: `let {name} = ...`. If it belongs to another \
                 function, pass it in as a parameter"
            )),
        };
        self.reports.join(name, error);
    }
}
