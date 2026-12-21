//! Looks through a program before it is compiled, to find out which runtime
//! it needs.

use nawia_types::Method;
use nawia_types::tree::{Block, Expr, ExprKind, Place, Program, StepKind, Stmt, StmtKind};

/// Whether a program calls a method that only the big runtime can do: the
/// maths that takes many steps, and text that needs big tables.
pub(crate) fn needs_full_runtime(program: &Program) -> bool {
    calls(program).iter().any(|method| {
        matches!(
            method,
            Method::FloatPow
                | Method::FloatExp
                | Method::FloatLn
                | Method::FloatSin
                | Method::FloatCos
                | Method::FloatTan
                | Method::FloatAtan2
                | Method::FloatToFixed
                | Method::StringParseFloat
                | Method::StringToUpper
                | Method::StringToLower
        )
    })
}

/// All calls of methods in a program.
fn calls(program: &Program) -> Vec<Method> {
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
    calls: Vec<Method>,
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
            if let StepKind::Index(index) | StepKind::Key(index) = &step.kind {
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
            ExprKind::Map(entries) => {
                for (key, value) in entries {
                    self.expr(key);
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
                self.calls.push(*method);
                self.expr(receiver);
                self.all(args);
            }
            ExprKind::ChangeInPlace {
                method,
                place,
                args,
            } => {
                self.calls.push(*method);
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
