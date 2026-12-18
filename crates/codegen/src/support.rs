//! Finds what can't be compiled yet.
//!
//! Everything is reported at once: one message for each kind of thing, with all
//! the places where the program uses it.

use nawia_diagnostics::{Diagnostic, Span};
use nawia_types::tree::{Block, Expr, ExprKind, Function, Program, Stmt, StmtKind};
use nawia_types::{Method, Type};

use crate::errors;

/// Something that is still missing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Missing {
    Arrays,
    Structs,
    Enums,
    Options,
    Results,
    Functions,
    Match,
    /// A method of a number.
    Method(Method),
}

impl Missing {
    /// For the title of the message.
    fn name(self) -> String {
        match self {
            Missing::Arrays => "Arrays".to_string(),
            Missing::Structs => "structs".to_string(),
            Missing::Enums => "enums".to_string(),
            Missing::Options => "Options".to_string(),
            Missing::Results => "Results".to_string(),
            Missing::Functions => "functions that are used as values".to_string(),
            Missing::Match => "`match`".to_string(),
            Missing::Method(method) => format!("`{}`", method.name()),
        }
    }

    /// What one of them is, for the labels.
    fn one(self) -> &'static str {
        match self {
            Missing::Arrays => "an Array",
            Missing::Structs => "a struct",
            Missing::Enums => "an enum",
            Missing::Options => "an Option",
            Missing::Results => "a Result",
            Missing::Functions => "a function as a value",
            Missing::Match | Missing::Method(_) => "used here",
        }
    }

    fn of_type(ty: &Type) -> Option<Self> {
        Some(match ty {
            Type::Array(_) => Missing::Arrays,
            Type::Struct(_) => Missing::Structs,
            Type::Enum(_) => Missing::Enums,
            Type::Option(_) => Missing::Options,
            Type::Result(..) => Missing::Results,
            Type::Function(..) => Missing::Functions,
            _ => return None,
        })
    }
}

/// One message for everything in the program that can't be compiled.
pub(crate) fn missing(program: &Program) -> Vec<Diagnostic> {
    let mut finder = Finder::default();
    for constant in &program.constants {
        finder.expr(&constant.value, None);
    }
    for function in &program.functions {
        finder.function(function);
    }
    let mut found = finder.found;
    for (_, places) in &mut found {
        places.sort_by_key(|(span, _)| span.start);
    }
    found.sort_by_key(|(_, places)| places[0].0.start);
    let messages = found.iter().map(|(missing, places)| {
        let help = match missing {
            // The interpreter doesn't have them either.
            Missing::Method(_) => "write a function that does the same, until it is there",
            _ => "use `nawia run`, which runs the program without compiling it",
        };
        errors::not_yet(&missing.name(), places, help)
    });
    messages.collect()
}

/// Whether a program calls this method somewhere.
pub(crate) fn uses(program: &Program, method: Method) -> bool {
    let mut finder = Finder::default();
    for function in &program.functions {
        finder.function(function);
    }
    finder.methods.contains(&method)
}

#[derive(Default)]
struct Finder {
    found: Vec<(Missing, Vec<(Span, String)>)>,
    /// All methods that the program calls.
    methods: Vec<Method>,
}

impl Finder {
    fn report(&mut self, missing: Missing, span: Span, label: String) {
        match self.found.iter_mut().find(|(other, _)| *other == missing) {
            Some((_, places)) => places.push((span, label)),
            None => self.found.push((missing, vec![(span, label)])),
        }
    }

    fn is_known(&self, missing: Missing) -> bool {
        self.found.iter().any(|(other, _)| *other == missing)
    }

    fn function(&mut self, function: &Function) {
        for param in &function.params {
            let param = &function.locals[param.0];
            if let Some(missing) = Missing::of_type(&param.ty) {
                self.report(missing, param.span, format!("this is {}", missing.one()));
            }
        }
        if let Some(missing) = Missing::of_type(&function.result) {
            let label = format!("this gives back {}", missing.one());
            self.report(missing, function.span, label);
        }
        self.block(&function.body, None);
    }

    /// `around` is what was already reported for the code around it. The parts
    /// of `"a" + "b"` don't need messages of their own.
    fn block(&mut self, block: &Block, around: Option<Missing>) {
        for statement in &block.statements {
            self.statement(statement);
        }
        if let Some(value) = &block.value {
            self.expr(value, around);
        }
    }

    fn statement(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let { value, .. } | StmtKind::Expr(value) => self.expr(value, None),
            // The variable got its value somewhere, and that was reported.
            StmtKind::Assign { value, .. } => self.expr(value, None),
            StmtKind::While {
                condition, body, ..
            } => {
                self.expr(condition, None);
                self.block(body, None);
            }
            StmtKind::ForRange {
                start, end, body, ..
            } => {
                self.expr(start, None);
                self.expr(end, None);
                self.block(body, None);
            }
            StmtKind::For { array, body, .. } => {
                self.expr(array, None);
                self.block(body, None);
            }
        }
    }

    fn expr(&mut self, expr: &Expr, around: Option<Missing>) {
        let mut inside = None;
        if let Some(missing) = Missing::of_type(&expr.ty) {
            inside = Some(missing);
            let is_variable = matches!(expr.kind, ExprKind::Local(_) | ExprKind::Constant(_));
            // For a variable, its declaration is already reported.
            if around != inside && !(is_variable && self.is_known(missing)) {
                self.report(missing, expr.span, format!("this is {}", missing.one()));
            }
        }
        match &expr.kind {
            ExprKind::Interpolation(parts) | ExprKind::Array(parts) => {
                self.all(parts, inside);
            }
            ExprKind::Struct(fields) => {
                for (_, value) in fields {
                    self.expr(value, inside);
                }
            }
            ExprKind::Variant { values, .. } => self.all(values, inside),
            ExprKind::Negate(value) | ExprKind::Not(value) | ExprKind::Try(value) => {
                self.expr(value, inside);
            }
            ExprKind::Binary { left, right, .. } => {
                self.expr(left, inside);
                self.expr(right, inside);
            }
            ExprKind::CallFunction { args, .. } | ExprKind::CallBuiltIn { args, .. } => {
                self.all(args, None);
            }
            ExprKind::CallMethod {
                method,
                receiver,
                args,
            } => {
                self.methods.push(*method);
                let is_there = matches!(
                    method,
                    Method::IntToFloat | Method::FloatSqrt | Method::ToString
                );
                let is_simple = matches!(
                    receiver.ty,
                    Type::Int | Type::Float | Type::Bool | Type::String | Type::Unit
                );
                if is_simple && !is_there {
                    let missing = Missing::Method(*method);
                    self.report(missing, expr.span, format!("it is {}", missing.one()));
                }
                self.expr(receiver, inside);
                self.all(args, None);
            }
            ExprKind::ChangeInPlace { args, .. } => self.all(args, None),
            ExprKind::CallValue { callee, args } => {
                self.expr(callee, None);
                self.all(args, None);
            }
            ExprKind::Index { base, index } => {
                self.expr(base, inside);
                self.expr(index, None);
            }
            ExprKind::Field { base, .. } => self.expr(base, inside),
            ExprKind::Block(block) => self.block(block, inside),
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => {
                self.expr(condition, None);
                self.block(then, inside);
                if let Some(otherwise) = otherwise {
                    self.expr(otherwise, inside);
                }
            }
            ExprKind::Match { subject, arms } => {
                let start = Span::new(expr.span.start, subject.span.end);
                let missing = Missing::Match;
                self.report(missing, start, format!("it is {}", missing.one()));
                self.expr(subject, None);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard, None);
                    }
                    self.expr(&arm.body, inside);
                }
            }
            ExprKind::Closure(closure) => self.block(&closure.body, None),
            ExprKind::Return(Some(value)) => self.expr(value, None),
            ExprKind::Return(None)
            | ExprKind::Break
            | ExprKind::Continue
            | ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::String(_)
            | ExprKind::Unit
            | ExprKind::Local(_)
            | ExprKind::Constant(_)
            | ExprKind::Function(_)
            | ExprKind::VariantFunction(_)
            | ExprKind::BuiltIn(_) => {}
        }
    }

    fn all(&mut self, exprs: &[Expr], around: Option<Missing>) {
        for expr in exprs {
            self.expr(expr, around);
        }
    }
}
