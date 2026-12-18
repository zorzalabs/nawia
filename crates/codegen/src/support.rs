//! Finds what can't be compiled yet.
//!
//! These are the methods that the interpreter doesn't have either. Everything
//! is reported at once: one message for each method, with all the places where
//! the program calls it.

use nawia_diagnostics::{Diagnostic, Span};
use nawia_types::Method;
use nawia_types::tree::{Block, Expr, ExprKind, Place, Program, StepKind, Stmt, StmtKind};

use crate::errors;

/// Whether the compiler knows a method.
fn is_there(method: Method) -> bool {
    matches!(
        method,
        Method::ToString
            | Method::IntToFloat
            | Method::FloatSqrt
            | Method::StringLength
            | Method::StringIsEmpty
            | Method::StringChars
            | Method::StringSlice
            | Method::StringContains
            | Method::StringStartsWith
            | Method::StringEndsWith
            | Method::StringParseInt
            | Method::StringParseFloat
            | Method::StringCodePoint
            | Method::ArrayLength
            | Method::ArrayIsEmpty
            | Method::ArrayGet
            | Method::ArrayFirst
            | Method::ArrayLast
            | Method::ArrayMap
            | Method::ArrayFilter
            | Method::ArrayEach
            | Method::ArrayFold
            | Method::ArrayAny
            | Method::ArrayAll
            | Method::ArrayFind
            | Method::ArrayContains
            | Method::ArraySlice
            | Method::ArrayConcat
            | Method::ArrayJoin
            | Method::ArrayPush
            | Method::ArrayPop
            | Method::ArrayInsert
            | Method::ArrayRemove
            | Method::ArrayClear
            | Method::OptionIsSome
            | Method::OptionIsNone
            | Method::OptionUnwrapOr
            | Method::OptionMap
            | Method::OptionAndThen
            | Method::OptionOkOr
            | Method::OptionExpect
            | Method::ResultIsOk
            | Method::ResultIsErr
            | Method::ResultUnwrapOr
            | Method::ResultMap
            | Method::ResultMapErr
            | Method::ResultAndThen
            | Method::ResultOk
            | Method::ResultExpect
    )
}

/// One message for each method in the program that can't be compiled.
pub(crate) fn missing(program: &Program) -> Vec<Diagnostic> {
    let mut found: Vec<(Method, Vec<(Span, String)>)> = Vec::new();
    for (method, span) in calls(program) {
        if is_there(method) {
            continue;
        }
        let place = (span, "it is used here".to_string());
        match found.iter_mut().find(|(other, _)| *other == method) {
            Some((_, places)) => places.push(place),
            None => found.push((method, vec![place])),
        }
    }
    for (_, places) in &mut found {
        places.sort_by_key(|(span, _)| span.start);
    }
    found.sort_by_key(|(_, places)| places[0].0.start);
    let messages = found.iter().map(|(method, places)| {
        errors::not_yet(
            &format!("`{}`", method.name()),
            places,
            "write a function that does the same, until it is there",
        )
    });
    messages.collect()
}

/// Whether a program calls this method somewhere.
pub(crate) fn uses(program: &Program, method: Method) -> bool {
    calls(program).iter().any(|(other, _)| *other == method)
}

/// All calls of methods in a program: which one, and where.
fn calls(program: &Program) -> Vec<(Method, Span)> {
    let mut finder = Finder { calls: Vec::new() };
    for constant in &program.constants {
        finder.expr(&constant.value);
    }
    for function in &program.functions {
        finder.block(&function.body);
    }
    finder.calls
}

struct Finder {
    calls: Vec<(Method, Span)>,
}

impl Finder {
    fn block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.statement(statement);
        }
        if let Some(value) = &block.value {
            self.expr(value);
        }
    }

    fn statement(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let { value, .. } | StmtKind::Expr(value) => self.expr(value),
            StmtKind::Assign { place, value, .. } => {
                self.place(place);
                self.expr(value);
            }
            StmtKind::While {
                condition, body, ..
            } => {
                self.expr(condition);
                self.block(body);
            }
            StmtKind::ForRange {
                start, end, body, ..
            } => {
                self.expr(start);
                self.expr(end);
                self.block(body);
            }
            StmtKind::For { array, body, .. } => {
                self.expr(array);
                self.block(body);
            }
        }
    }

    /// The code in the `[ ]` of a place.
    fn place(&mut self, place: &Place) {
        for step in &place.steps {
            if let StepKind::Index(index) = &step.kind {
                self.expr(index);
            }
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Interpolation(parts)
            | ExprKind::Array(parts)
            | ExprKind::Variant { values: parts, .. }
            | ExprKind::CallFunction { args: parts, .. }
            | ExprKind::CallBuiltIn { args: parts, .. } => self.all(parts),
            ExprKind::Struct(fields) => {
                for (_, value) in fields {
                    self.expr(value);
                }
            }
            ExprKind::Negate(value)
            | ExprKind::Not(value)
            | ExprKind::Try(value)
            | ExprKind::Field { base: value, .. }
            | ExprKind::Return(Some(value)) => self.expr(value),
            ExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::CallMethod {
                method,
                receiver,
                args,
            } => {
                self.calls.push((*method, expr.span));
                self.expr(receiver);
                self.all(args);
            }
            ExprKind::ChangeInPlace {
                method,
                place,
                args,
            } => {
                self.calls.push((*method, expr.span));
                self.place(place);
                self.all(args);
            }
            ExprKind::CallValue { callee, args } => {
                self.expr(callee);
                self.all(args);
            }
            ExprKind::Index { base, index } => {
                self.expr(base);
                self.expr(index);
            }
            ExprKind::Block(block) => self.block(block),
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => {
                self.expr(condition);
                self.block(then);
                if let Some(otherwise) = otherwise {
                    self.expr(otherwise);
                }
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&arm.body);
                }
            }
            ExprKind::Closure(closure) => self.block(&closure.body),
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

    fn all(&mut self, exprs: &[Expr]) {
        for expr in exprs {
            self.expr(expr);
        }
    }
}
