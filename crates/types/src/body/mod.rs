//! Checks the code in functions.
//!
//! Types flow in two directions. Where the context says what it needs, as in
//! `let x: Float = ...`, that is handed down into the expression as a
//! [`Want`]. So a mistake is found at the smallest piece of code that is wrong,
//! and the message can point at the place that asked for the type. Where the
//! context says nothing, the type is worked out from the parts of the
//! expression.
//!
//! After a mistake, the type is [`Type::Error`], which fits everywhere.

mod calls;
mod closures;
mod control;
mod expressions;
mod finish;
mod matches;
mod methods;
mod mismatch;
mod names;
mod operators;
mod places;
mod question;
mod session;
mod statements;
mod structs;
mod unused;
mod variants;
mod warnings;

use std::collections::{HashMap, HashSet};

use nawia_diagnostics::Span;
use nawia_syntax::ast;

use crate::built_in::Needs;
use crate::declarations::Globals;
use crate::infer::Unknowns;
use crate::notes::{self, CURSOR, Cursor, What};
use crate::reports::Reports;
use crate::{ConstantId, FunctionId, LocalId, Options, Type, tree};

/// The type that the context needs, and why.
#[derive(Debug, Clone)]
pub(crate) struct Want {
    pub ty: Type,
    pub why: Why,
}

/// The code that decided which type is needed, and what to say about it.
#[derive(Debug, Clone)]
pub(crate) struct Why {
    pub span: Option<Span>,
    pub text: String,
    /// Whether the first branch of an `if` or `match` decided it.
    pub is_branch: bool,
    pub decider: Decider,
}

/// The kind of code that decided which type is needed. If a value doesn't
/// fit, this says what else could change: the value is not always the side
/// that is wrong.
#[derive(Debug, Clone, Default)]
pub(crate) enum Decider {
    /// Nothing that the writer could change, or nothing we know about.
    #[default]
    Other,
    /// The type that is written for a new name, as in `let x: Int`.
    Written { name: String, ty: Type },
    /// The result type of a function.
    Result { function: String, ty: Type },
    /// The type of a parameter of a function of the program.
    Param {
        function: String,
        name: String,
        ty: Type,
    },
    /// The type of a field, for a value in `Point { x: 1.0 }`.
    Field { name: String, of: String, ty: Type },
    /// A variable or a part of one that gets a new value. `is_whole` says
    /// that it is the variable itself.
    Variable {
        code: String,
        ty: Type,
        is_whole: bool,
    },
    /// The first of the items of an array, or of the keys or values of a map.
    First { what: &'static str },
    /// The other results of the same closure.
    ClosureResults,
    /// The place that takes a closure, for the type of one of its parameters.
    ClosureParam,
}

impl Why {
    pub fn new(span: Span, text: impl Into<String>) -> Self {
        Why {
            span: Some(span),
            text: text.into(),
            is_branch: false,
            decider: Decider::Other,
        }
    }

    /// A reason that has no place in the program.
    pub fn general(text: impl Into<String>) -> Self {
        Why {
            span: None,
            text: text.into(),
            is_branch: false,
            decider: Decider::Other,
        }
    }

    pub fn decided_by(mut self, decider: Decider) -> Self {
        self.decider = decider;
        self
    }
}

/// Something that can be checked only when all types are known.
#[derive(Debug, Clone)]
enum Later {
    /// Whether the operator works on this type.
    Operator {
        op: ast::BinaryOp,
        span: Span,
        ty: Type,
    },
    /// Whether it is fine that nobody uses this value.
    Unused(Box<unused::Unused>),
    /// Whether values of this type can be compared with `==`.
    Compare { span: Span, ty: Type },
    /// Whether a `match` covers everything.
    Match(matches::Cases),
    /// Whether a method or function works on this type.
    Needs { needs: Needs, span: Span, ty: Type },
}

/// A local variable while its function is checked.
#[derive(Debug, Clone)]
pub(crate) struct Variable {
    name: String,
    span: Span,
    ty: Type,
    kind: VariableKind,
    /// Whether a closure uses it from outside.
    is_captured: bool,
    /// Whether its value is read somewhere.
    is_used: bool,
    /// Whether it gets a new value somewhere.
    is_changed: bool,
    /// In `A(x) | B(x)`, the first `x` stands for both. The second one is only
    /// there to compare the types, and this is the number of the first.
    twin_of: Option<usize>,
}

impl Variable {
    fn new(name: &str, span: Span, ty: Type, kind: VariableKind) -> Self {
        Variable {
            name: name.to_string(),
            span,
            ty,
            kind,
            is_captured: false,
            is_used: false,
            is_changed: false,
            twin_of: None,
        }
    }
}

/// How a variable came to be.
#[derive(Debug, Clone, Copy, PartialEq)]
enum VariableKind {
    /// `let`, and where that word is.
    Let(Span),
    /// `var`, and where that word is.
    Var(Span),
    /// A parameter of a function or closure.
    Param,
    /// A name between `for` and `in`.
    Loop,
    /// A name in a pattern.
    Pattern,
    /// The `y` in a pattern such as `Point { y }`.
    ShortField,
}

/// A function or closure that is being checked.
#[derive(Debug, Clone)]
struct Frame {
    /// The type of its result.
    result: Want,
    /// The loops around the current code, the innermost one last. Each one says
    /// whether it has a `break` so far.
    loops: Vec<bool>,
    /// How many variables there were before it.
    first_variable: usize,
    /// The variables from outside that it uses.
    captures: Vec<LocalId>,
}

/// Checks one function.
#[derive(Debug, Clone)]
pub(crate) struct Body<'a> {
    globals: &'a Globals,
    source: &'a str,
    reports: Reports,
    /// How many mistakes there were before this function.
    reports_before: usize,
    unknowns: Unknowns,
    variables: Vec<Variable>,
    /// The names that can be used here, the innermost block last.
    scopes: Vec<HashMap<String, LocalId>>,
    frames: Vec<Frame>,
    later: Vec<Later>,
    /// Whether this is a copy that only finds out if something would work.
    is_trying: bool,
    /// The variable whose value is being checked, if that is a closure.
    naming: Option<String>,
    /// If the function has no result type: its name, and where one would go.
    missing_result: Option<(Span, usize)>,
    options: Options,
    /// Like [`Globals::lost`], but only for this function.
    lost: HashSet<String>,
    /// How many notes for an editor there were before this function.
    notes_before: usize,
    /// Whether this function has the editor's cursor in it.
    has_cursor: bool,
}

impl<'a> Body<'a> {
    pub fn new(globals: &'a Globals, source: &'a str, options: Options, reports: Reports) -> Self {
        Body {
            globals,
            source,
            reports_before: reports.count,
            notes_before: reports.notes.as_ref().map_or(0, |notes| notes.uses.len()),
            has_cursor: false,
            reports,
            unknowns: Unknowns::default(),
            variables: Vec::new(),
            scopes: Vec::new(),
            frames: Vec::new(),
            later: Vec::new(),
            is_trying: false,
            naming: None,
            missing_result: None,
            options,
            lost: HashSet::new(),
        }
    }

    /// Checks a function, and gives back its tree and all messages so far.
    pub fn function(mut self, id: FunctionId, item: &ast::Function) -> (tree::Function, Reports) {
        let globals = self.globals;
        let signature = &globals.functions[id.0];
        // The parameters and the body share one scope.
        self.scopes.push(HashMap::new());
        let params = (signature.params.iter())
            .map(|param| {
                let (ty, kind) = (param.ty.clone(), VariableKind::Param);
                let id = self.add_variable(Variable::new(&param.name, param.span, ty, kind));
                self.note_variable(param.span, id);
                // A repeated parameter is already reported.
                self.scopes[0].entry(param.name.clone()).or_insert(id);
                id
            })
            .collect();
        let result = Want {
            ty: signature.result.clone(),
            why: match signature.result_span {
                Some(span) => {
                    let result = globals.one(&signature.result);
                    Why::new(
                        span,
                        format!("`{}` says it returns {result}", signature.name),
                    )
                    .decided_by(Decider::Result {
                        function: signature.name.clone(),
                        ty: signature.result.clone(),
                    })
                }
                None => Why::new(
                    signature.span,
                    format!(
                        "`{}` has no result type, so it returns nothing",
                        signature.name
                    ),
                ),
            },
        };
        self.frames.push(Frame {
            result: result.clone(),
            loops: Vec::new(),
            first_variable: 0,
            captures: Vec::new(),
        });
        // What `main` returns has its own rules.
        if signature.result_span.is_none() && signature.name != "main" {
            let head = self.source[..item.body.span.start].trim_end();
            self.missing_result = Some((signature.span, head.len()));
        }
        let mut body = self.block_here(&item.body, Some(&result));
        self.check_later();
        self.finish_block(&mut body);
        self.check_variables();
        self.settle_notes();
        let function = tree::Function {
            name: signature.name.clone(),
            span: signature.span,
            params,
            result: signature.result.clone(),
            locals: self.finish_locals(),
            body,
        };
        (function, self.reports)
    }

    /// Checks a constant, and gives back its value, its type and all messages
    /// so far. The type is `Error` if there is a mistake.
    pub fn constant(mut self, id: ConstantId, item: &ast::Constant) -> (tree::Expr, Reports) {
        let info = &self.globals.constants[id.0];
        let want = info.ty_span.map(|span| Want {
            ty: info.ty.clone(),
            why: Why::new(
                span,
                format!("the type {} is written here", self.globals.show(&info.ty)),
            )
            .decided_by(Decider::Written {
                name: info.name.clone(),
                ty: info.ty.clone(),
            }),
        });
        let mut value = self.expr(&item.value, want.as_ref());
        self.check_later();
        self.finish_expr(&mut value);
        self.settle_notes();
        (value, self.reports)
    }

    /// Whether this is the value of a constant, where nothing can be called.
    fn is_in_constant(&self) -> bool {
        self.frames.is_empty()
    }

    /// Whether this function has a mistake that could be the cause of others.
    fn has_errors(&self) -> bool {
        self.globals.is_incomplete || self.reports.count > self.reports_before
    }

    fn look(&self, ty: &Type) -> Type {
        self.unknowns.look(ty)
    }

    fn frame(&mut self) -> &mut Frame {
        self.frames
            .last_mut()
            .expect("code is always in a function")
    }

    /// Asks for a type that has to be known at this point. `ty` is an unknown.
    fn need_type(&mut self, ty: &Type) {
        // An earlier mistake may be the reason why it isn't known.
        if !self.has_errors() {
            self.report_undecided(ty);
        }
        let _ = self.unknowns.unify(ty, &Type::Error, Span::at(0));
    }

    /// The code of a span.
    fn code(&self, span: Span) -> &'a str {
        self.source.get(span.start..span.end).unwrap_or("")
    }
}

// Notes for an editor, see [`crate::notes`].
impl Body<'_> {
    /// Takes note of what the name at `span` stands for.
    fn note(&mut self, span: Span, what: What) {
        self.reports.note(span, what);
    }

    /// Takes note that the name at `span` stands for a variable.
    fn note_variable(&mut self, span: Span, id: LocalId) {
        if self.reports.notes.is_some() {
            let variable = self.variable_note(id);
            self.note(span, What::Variable(variable));
        }
    }

    fn variable_note(&self, id: LocalId) -> notes::Variable {
        let variable = &self.variables[id.0];
        notes::Variable {
            name: variable.name.clone(),
            declared: variable.span,
            ty: variable.ty.clone(),
            kind: match variable.kind {
                VariableKind::Let(_) => notes::VariableKind::Let,
                VariableKind::Var(_) => notes::VariableKind::Var,
                VariableKind::Param => notes::VariableKind::Param,
                VariableKind::Loop => notes::VariableKind::Loop,
                VariableKind::Pattern | VariableKind::ShortField => notes::VariableKind::Pattern,
            },
        }
    }

    /// If the editor's cursor stands where this name is: takes note of the
    /// variables that can be seen from here. Returns whether it is there.
    fn cursor_at_name(&mut self, name: &str) -> bool {
        if name != CURSOR || self.reports.notes.is_none() {
            return false;
        }
        let mut variables: Vec<notes::Variable> = Vec::new();
        // From the inside out, so that the nearest one of a name is taken.
        for scope in self.scopes.iter().rev() {
            let mut ids: Vec<LocalId> = scope.values().copied().collect();
            ids.sort_by_key(|id| id.0);
            ids.dedup();
            for id in ids {
                let variable = self.variable_note(id);
                if variables.iter().all(|known| known.name != variable.name) {
                    variables.push(variable);
                }
            }
        }
        self.set_cursor(Cursor::Name(variables));
        true
    }

    /// If the editor's cursor stands after a dot, where this name is: takes
    /// note of the value before the dot. Returns whether it is there.
    fn cursor_after_dot(&mut self, name: &str, ty: &Type, base: Span) -> bool {
        if name != CURSOR || self.reports.notes.is_none() {
            return false;
        }
        let ty = ty.clone();
        self.set_cursor(Cursor::AfterDot { ty, base });
        true
    }

    fn set_cursor(&mut self, cursor: Cursor) {
        self.has_cursor = true;
        if let Some(notes) = &mut self.reports.notes {
            notes.cursor = Some(cursor);
        }
    }

    /// Fills in the types that are known only now, at the end of a function.
    fn settle_notes(&mut self) {
        if let Some(notes) = &mut self.reports.notes {
            notes.settle(self.notes_before, self.has_cursor, &self.unknowns);
        }
    }
}
