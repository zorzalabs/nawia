//! Checks code that comes in pieces, as in a REPL.
//!
//! Each input is checked on its own, and can use everything from the inputs
//! before it. A name can be declared again, and then the new meaning counts from
//! there on. The old code was checked with the old types, so it keeps the old
//! meaning: otherwise it could suddenly get values that don't fit. Only if a
//! function has the same types as before, the old code uses the new one too.

use std::collections::HashMap;

use nawia_diagnostics::Diagnostic;
use nawia_syntax::ast::{Binding, ItemKind, StmtKind};
use nawia_syntax::{ast, parse_input};

use crate::body::{Body, Variable};
use crate::declarations::{ConstantInfo, Globals, Signature, TO_STRING, Value};
use crate::reports::Reports;
use crate::tree::{self, Block, Constant, Program};
use crate::{ConstantId, FunctionId, LocalId, Options, join};

/// Everything that was declared in an interactive session.
#[derive(Debug, Clone)]
pub struct Session {
    /// All inputs so far. The spans of all messages and trees count from its
    /// start, so that a message can point at an earlier input.
    source: String,
    globals: Globals,
    program: Program,
    variables: Vec<Variable>,
    /// The `var`s outside of functions. The `let`s are constants, so that
    /// functions can use them, as in a file.
    names: HashMap<String, LocalId>,
}

/// What came out of an input.
#[derive(Debug, Clone)]
pub struct Added {
    /// The session with this input. Whoever runs the code decides whether to go
    /// on with it, or with the old one, as if the input had never been there.
    pub session: Session,
    /// What is wrong.
    pub diagnostics: Vec<Diagnostic>,
    /// What to run, if there are no errors.
    pub code: Option<Code>,
    /// What else is good to know.
    pub notes: Vec<String>,
}

/// The code of an input.
#[derive(Debug, Clone)]
pub struct Code {
    /// The statements. All inputs share their variables, as if they were one
    /// function.
    pub block: Block,
    /// The type of the block's value, the way a program writes it, with `_` for
    /// a part that nothing decides.
    pub value_type: Option<String>,
    /// How many variables there are now.
    pub variable_count: usize,
    /// The variables that become constants as soon as the code has run.
    pub constants: Vec<(LocalId, ConstantId)>,
}

impl Default for Session {
    fn default() -> Self {
        let mut globals = Globals::new();
        globals.is_session = true;
        Session {
            source: String::new(),
            globals,
            program: Program {
                structs: Vec::new(),
                enums: Vec::new(),
                functions: Vec::new(),
                constants: Vec::new(),
                constant_order: Vec::new(),
                main: None,
            },
            variables: Vec::new(),
            names: HashMap::new(),
        }
    }
}

impl Session {
    /// All inputs so far, which is the text that the spans belong to.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// All declarations so far.
    pub fn program(&self) -> &Program {
        &self.program
    }

    /// Checks an input and adds it.
    pub fn add(&self, input: &str) -> Added {
        let mut session = self.clone();
        let mut notes = Vec::new();
        // The parser sees spaces instead of the earlier inputs. So the spans
        // are right without any extra work.
        let mut blank: String = (self.source.bytes())
            .map(|byte| if byte == b'\n' { '\n' } else { ' ' })
            .collect();
        blank.push_str(input);
        session.source.push_str(input);
        if !input.ends_with('\n') {
            session.source.push('\n');
        }
        let parsed = parse_input(&blank);

        let mut reports = Reports::default();
        session.globals.lost.clear();
        session.globals.corrected.clear();
        let old_functions = session.forget(&parsed.program, &mut notes);
        let (source, globals) = (&session.source, &mut session.globals);
        globals.collect(source, &parsed.program, &parsed.diagnostics, &mut reports);

        let options = Options {
            unused_values: false,
            needs_main: false,
        };
        let items = parsed.program.items.iter();
        let items = items.filter_map(|item| match &item.kind {
            ItemKind::Function(item) => Some(item),
            _ => None,
        });
        for item in items {
            let id = FunctionId(session.program.functions.len());
            let body = Body::new(&session.globals, &session.source, options, reports);
            let (function, after) = body.function(id, item);
            session.program.functions.push(function);
            reports = after;
        }
        let body = Body::new(&session.globals, &session.source, options, reports);
        let (variables, names) = (session.variables.clone(), session.names.clone());
        let input = body.input(&parsed.code, variables, names);
        let (diagnostics, has_errors) = join(parsed.diagnostics, input.reports);
        if has_errors {
            notes.clear();
            return Added {
                session,
                diagnostics,
                code: None,
                notes,
            };
        }

        session.replace_functions(&old_functions, &mut notes);
        session.program.structs.clone_from(&session.globals.structs);
        session.program.enums.clone_from(&session.globals.enums);
        session.variables = input.variables;
        let constants = session.declare(&parsed.code, &input.block, &input.names);
        Added {
            code: Some(Code {
                block: input.block,
                value_type: input.value_type,
                variable_count: session.variables.len(),
                constants,
            }),
            session,
            diagnostics,
            notes,
        }
    }

    /// Makes room for declarations whose names are taken. Gives back the old
    /// functions among them.
    fn forget(&mut self, new: &ast::Program, notes: &mut Vec<String>) -> Vec<FunctionId> {
        let mut old_functions = Vec::new();
        for item in &new.items {
            match &item.kind {
                ItemKind::Struct(ast::Struct { name, .. })
                | ItemKind::Enum(ast::Enum { name, .. }) => {
                    if self.globals.forget_type(&name.text) {
                        notes.push(format!(
                            "`{}` is a new type now. Values from before still have the old one.",
                            name.text
                        ));
                    }
                }
                ItemKind::Function(item) if item.name.text != TO_STRING => {
                    let name = &item.name.text;
                    self.names.remove(name);
                    self.globals.session_variables.remove(name);
                    if let Some(Value::Function(id)) = self.globals.values.remove(name) {
                        old_functions.push(id);
                    }
                }
                _ => {}
            }
        }
        old_functions
    }

    /// Lets old code use the new functions, where the types are the same.
    fn replace_functions(&mut self, old_functions: &[FunctionId], notes: &mut Vec<String>) {
        let signatures = &self.globals.functions;
        let functions = &mut self.program.functions;
        for new in 0..signatures.len() {
            for old in 0..new {
                if fits(&signatures[old], &signatures[new]) {
                    functions[old] = functions[new].clone();
                }
            }
        }
        for old in old_functions {
            let old = &signatures[old.0];
            let new = signatures.iter().rev().find(|new| new.name == old.name);
            if new.is_some_and(|new| !fits(old, new)) {
                notes.push(format!(
                    "`{}` has other types now. Functions from before still use the old one.",
                    old.name
                ));
            }
        }
    }

    /// Declares the variables outside of functions.
    fn declare(
        &mut self,
        code: &ast::Block,
        block: &Block,
        names: &HashMap<String, LocalId>,
    ) -> Vec<(LocalId, ConstantId)> {
        let mut constants = Vec::new();
        for (statement, typed) in code.statements.iter().zip(&block.statements) {
            let StmtKind::Let {
                name: Binding::Name(name),
                ..
            } = &statement.kind
            else {
                continue;
            };
            let tree::StmtKind::Let { value, .. } = &typed.kind else {
                continue;
            };
            let name = &name.text;
            let Some(&local) = names.get(name) else {
                continue;
            };
            let variable = &self.variables[local.0];
            self.globals.values.remove(name);
            self.names.remove(name);
            self.globals.session_variables.remove(name);
            if variable.is_var() {
                self.names.insert(name.clone(), local);
                self.globals.session_variables.insert(name.clone());
                continue;
            }
            let id = ConstantId(self.globals.constants.len());
            self.globals.constants.push(ConstantInfo {
                name: name.clone(),
                span: variable.span(),
                ty: variable.ty().clone(),
                ty_span: None,
            });
            self.globals
                .values
                .insert(name.clone(), Value::Constant(id));
            self.program.constants.push(Constant {
                name: name.clone(),
                span: variable.span(),
                value: value.clone(),
            });
            constants.push((local, id));
        }
        constants
    }
}

/// Whether code that was checked with the old function can call the new one.
fn fits(old: &Signature, new: &Signature) -> bool {
    old.name == new.name
        && old.result == new.result
        && old.params.len() == new.params.len()
        && (old.params.iter().zip(&new.params)).all(|(old, new)| old.ty == new.ty)
}
