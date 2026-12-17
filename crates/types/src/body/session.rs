//! Code of an interactive session, which has no function around it.

use std::collections::HashMap;

use nawia_diagnostics::Span;
use nawia_syntax::ast;

use super::{Body, Frame, Variable, VariableKind, Want, Why};
use crate::reports::Reports;
use crate::tree::Block;
use crate::{LocalId, Type};

/// What was found in the code of one input.
pub(crate) struct InputBody {
    pub block: Block,
    /// The type of its value, the way a person writes it.
    pub value_type: Option<String>,
    /// The variables of the whole session.
    pub variables: Vec<Variable>,
    /// The names that this input has declared.
    pub names: HashMap<String, LocalId>,
    pub reports: Reports,
}

impl Variable {
    pub fn ty(&self) -> &Type {
        &self.ty
    }

    pub fn span(&self) -> Span {
        self.span
    }

    pub fn is_var(&self) -> bool {
        matches!(self.kind, VariableKind::Var(_))
    }
}

impl Body<'_> {
    /// Checks the code of an input. `variables` are those of the session so
    /// far, and `scope` has the names that still mean one of them.
    pub fn input(
        mut self,
        code: &ast::Block,
        variables: Vec<Variable>,
        scope: HashMap<String, LocalId>,
    ) -> InputBody {
        let old_variables = variables.len();
        self.variables = variables;
        // New names are kept apart, because they may hide old ones.
        self.scopes = vec![scope, HashMap::new()];
        self.frames.push(Frame {
            // `return` and `?` end the input, with a value of any type.
            result: Want {
                ty: Type::Error,
                why: Why::general(""),
            },
            loops: Vec::new(),
            first_variable: 0,
            captures: Vec::new(),
        });
        let mut block = self.block_here(code, None);
        let value_type = block.value.as_ref().map(|value| {
            let ty = self.unknowns.fill(&value.ty);
            let shown = self.globals.show(&ty);
            self.settle(&ty);
            shown
        });
        self.check_later();
        self.finish_block(&mut block);
        for index in old_variables..self.variables.len() {
            let mut ty = self.variables[index].ty.clone();
            self.finish_type(&mut ty, self.variables[index].span);
            self.variables[index].ty = ty;
        }
        InputBody {
            block,
            value_type,
            variables: self.variables,
            names: self.scopes.pop().unwrap_or_default(),
            reports: self.reports,
        }
    }

    /// A value that is only shown, such as `Ok(1)` or `[]`, can have a type
    /// that nothing decides. That is no problem, since no other code gets it.
    /// Any type will do for the open parts.
    fn settle(&mut self, ty: &Type) {
        if let Type::Unknown(_) = ty {
            let _ = self.unknowns.unify(ty, &Type::Unit, Span::at(0));
        }
        for part in ty.parts() {
            self.settle(part);
        }
    }
}
