//! Walks through the tree of a program and does what it says.

use std::ops::ControlFlow;
use std::rc::Rc;

use nawia_diagnostics::{Diagnostic, Span};
use nawia_types::tree::{BinaryOp, Block, Expr, ExprKind, Program, Stmt, StmtKind};
use nawia_types::{BuiltIn, FunctionId, LocalId, Type};

use crate::map::{Key, Table};
use crate::panics::Length;
use crate::places::{missing_key, position};
use crate::value::{Function, Items, Owner, Shared, Value};
use crate::{Host, panics};

/// Why the normal flow of the code was left.
#[derive(Debug)]
pub(crate) enum Stop {
    /// `return`, or a `?` that found no value.
    Return(Value),
    Break,
    Continue,
    Panic(Box<Diagnostic>),
    /// The host wants no more output.
    Closed,
}

impl From<Diagnostic> for Stop {
    fn from(panic: Diagnostic) -> Self {
        Stop::Panic(Box::new(panic))
    }
}

/// Calls stop this many levels before the limit. So the message is about a call
/// and not about some piece of code in it, unless that is very deep itself.
const RESERVE: usize = 50;

/// The result of running a piece of code.
pub(crate) type Run<T> = Result<T, Stop>;

/// The place of a variable.
#[derive(Debug)]
pub(crate) enum Slot {
    /// Only the function itself uses it.
    Own(Value),
    /// A closure captured it.
    Shared(Shared),
}

/// A running program.
pub(crate) struct Machine<'h> {
    program: Rc<Program>,
    host: &'h mut dyn Host,
    pub constants: Vec<Value>,
    /// The variables of all functions that are running, one after the other.
    pub slots: Vec<Slot>,
    /// Where the variables of the current function start.
    pub base: usize,
    /// How many evaluations are nested right now.
    depth: usize,
    max_depth: usize,
    /// How many calls are nested right now.
    calls: usize,
    /// See [`Finished::copied`](crate::Finished::copied).
    pub copied: u64,
}

impl<'h> Machine<'h> {
    pub fn new(program: Rc<Program>, host: &'h mut dyn Host) -> Self {
        Machine {
            program,
            max_depth: host.max_depth(),
            host,
            constants: Vec::new(),
            slots: Vec::new(),
            base: 0,
            depth: 0,
            calls: 0,
            copied: 0,
        }
    }

    /// The program. It is shared, so that the machine can change while its
    /// code is read.
    pub fn program(&self) -> Rc<Program> {
        Rc::clone(&self.program)
    }

    pub fn work_out_constants(&mut self) -> Run<()> {
        let program = self.program();
        self.constants.resize(program.constants.len(), Value::Unit);
        for id in &program.constant_order {
            self.constants[id.0] = self.eval(&program.constants[id.0].value)?;
        }
        Ok(())
    }

    // Variables.

    /// The value of a variable.
    pub fn get(&self, local: LocalId) -> Value {
        match &self.slots[self.base + local.0] {
            Slot::Own(value) => value.clone(),
            Slot::Shared(place) => place.borrow().clone(),
        }
    }

    /// Makes a new variable. Each time that a `let` runs, this is another one,
    /// even if it is the same code, so closures from different rounds of a
    /// loop don't share it.
    pub fn declare(&mut self, local: LocalId, value: Value) {
        let base = self.base;
        self.slots[base + local.0] = Slot::Own(value);
    }

    // Calls.

    /// Calls a function of the program. `span` is the call.
    pub fn call_function(&mut self, id: FunctionId, args: Vec<Value>, span: Span) -> Run<Value> {
        let program = self.program();
        let function = &program.functions[id.0];
        let outer = self.enter(function.locals.len(), span)?;
        for (param, arg) in function.params.iter().zip(args) {
            self.declare(*param, arg);
        }
        let result = self.block(&function.body);
        self.leave(outer);
        returned(result)
    }

    /// Makes room for the variables of a function. The result is needed to
    /// [`leave`](Self::leave) it again.
    pub fn enter(&mut self, size: usize, span: Span) -> Run<usize> {
        if self.depth + RESERVE >= self.max_depth {
            return Err(panics::too_deep(span, self.calls).into());
        }
        self.calls += 1;
        self.depth += 1;
        let outer = std::mem::replace(&mut self.base, self.slots.len());
        let size = self.slots.len() + size;
        self.slots.resize_with(size, || Slot::Own(Value::Unit));
        Ok(outer)
    }

    pub fn leave(&mut self, outer: usize) {
        self.slots.truncate(self.base);
        self.base = outer;
        self.calls -= 1;
        self.depth -= 1;
    }

    /// Goes one level deeper, if the call stack has room for it.
    fn deeper(&mut self, span: Span) -> Run<()> {
        if self.depth >= self.max_depth {
            return Err(panics::too_deep(span, self.calls).into());
        }
        self.depth += 1;
        Ok(())
    }

    /// Calls a function that every program has.
    pub fn call_built_in(&mut self, function: BuiltIn, args: Vec<Value>, span: Span) -> Run<Value> {
        match (function, &args[..]) {
            (BuiltIn::Print, [value]) => {
                let line = self.text(value, span)?;
                match self.host.print(&line) {
                    ControlFlow::Continue(()) => Ok(Value::Unit),
                    ControlFlow::Break(()) => Err(Stop::Closed),
                }
            }
            (BuiltIn::Panic, [Value::String(message)]) => {
                Err(panics::by_program(message, span).into())
            }
            (BuiltIn::Min, [a, b]) => Ok(in_order(a, b).0),
            (BuiltIn::Max, [a, b]) => Ok(in_order(a, b).1),
            _ => unreachable!("the checker counts the arguments"),
        }
    }

    // Statements.

    pub fn block(&mut self, block: &Block) -> Run<Value> {
        self.deeper(block.span)?;
        let result = self.statements(block);
        self.depth -= 1;
        result
    }

    fn statements(&mut self, block: &Block) -> Run<Value> {
        for statement in &block.statements {
            self.statement(statement)?;
        }
        match &block.value {
            Some(value) => self.eval(value),
            None => Ok(Value::Unit),
        }
    }

    fn statement(&mut self, statement: &Stmt) -> Run<()> {
        match &statement.kind {
            StmtKind::Let { local, value } => {
                let value = self.eval(value)?;
                if let Some(local) = local {
                    self.declare(*local, value);
                }
            }
            StmtKind::Expr(value) => {
                self.eval(value)?;
            }
            StmtKind::While {
                condition, body, ..
            } => {
                while self.condition(condition)? {
                    if self.round(body)?.is_break() {
                        break;
                    }
                }
            }
            StmtKind::ForRange {
                local,
                start,
                end,
                inclusive,
                body,
            } => {
                let (start, end) = (self.int(start)?, self.int(end)?);
                // An `end` that counts could be the biggest Int, so there may
                // be no number behind it.
                let mut next = Some(start);
                while let Some(number) =
                    next.filter(|&next| next < end || (*inclusive && next == end))
                {
                    if let Some(local) = local {
                        self.declare(*local, Value::Int(number));
                    }
                    if self.round(body)?.is_break() {
                        break;
                    }
                    next = number.checked_add(1);
                }
            }
            StmtKind::For { local, array, body } => {
                // The loop holds on to the array as it is now. If the body
                // changes the variable, that makes a copy.
                let Value::Array(items) = self.eval(array)? else {
                    unreachable!("the checker allows only arrays here");
                };
                for item in items.iter() {
                    if let Some(local) = local {
                        self.declare(*local, item.clone());
                    }
                    if self.round(body)?.is_break() {
                        break;
                    }
                }
            }
            StmtKind::Assign { place, op, value } => {
                self.assign(place, *op, value, statement.span)?;
            }
        }
        Ok(())
    }

    /// One round of a loop. Says whether the loop goes on.
    fn round(&mut self, body: &Block) -> Run<ControlFlow<()>> {
        match self.block(body) {
            Ok(_) | Err(Stop::Continue) => Ok(ControlFlow::Continue(())),
            Err(Stop::Break) => Ok(ControlFlow::Break(())),
            Err(stop) => Err(stop),
        }
    }

    // Expressions.

    /// Works out the value of an expression.
    pub fn eval(&mut self, expr: &Expr) -> Run<Value> {
        self.deeper(expr.span)?;
        let value = self.value_of(expr);
        self.depth -= 1;
        value
    }

    fn value_of(&mut self, expr: &Expr) -> Run<Value> {
        let span = expr.span;
        Ok(match &expr.kind {
            ExprKind::Int(value) => Value::Int(*value),
            ExprKind::Float(value) => Value::Float(*value),
            ExprKind::Bool(value) => Value::Bool(*value),
            ExprKind::String(text) => Value::string(text.as_str()),
            ExprKind::Unit => Value::Unit,
            ExprKind::Interpolation(parts) => return self.interpolation(parts),
            ExprKind::Array(items) => Value::array(self.values(items)?),
            ExprKind::Struct(fields) => {
                let Type::Struct(id) = expr.ty else {
                    unreachable!("the type of a struct literal is a struct");
                };
                // The fields are worked out in the order in which they are
                // written, and stored in the order of the declaration.
                let mut values = vec![Value::Unit; fields.len()];
                for (index, value) in fields {
                    values[*index] = self.eval(value)?;
                }
                Value::Struct(id, Items::new(values))
            }
            ExprKind::Variant { index, values } => {
                let values = self.values(values)?;
                Value::variant(owner(&expr.ty), *index, values)
            }
            ExprKind::Map(entries) => {
                let mut table = Table::default();
                for (key, value) in entries {
                    let key = Key::of(&self.eval(key)?);
                    // If two keys are the same, the later value wins.
                    table.insert(key, self.eval(value)?);
                }
                Value::Map(Rc::new(table))
            }
            ExprKind::Index { base, index } => {
                let items = match self.eval(base)? {
                    Value::Array(items) => items,
                    Value::Map(table) => {
                        let key = self.eval(index)?;
                        return match table.get(&Key::of(&key)) {
                            Some(value) => Ok(value.clone()),
                            None => Err(missing_key(&Key::of(&key), span).into()),
                        };
                    }
                    _ => unreachable!("the checker allows only arrays and maps here"),
                };
                let index = self.int(index)?;
                match position(index, items.len()) {
                    Some(at) => items[at].clone(),
                    None => {
                        let length = Length::of(items.len());
                        let panic = panics::no_item(index, &length, span);
                        return Err(panic.with_help(panics::USE_GET).into());
                    }
                }
            }
            ExprKind::Field { base, index } => match self.eval(base)? {
                Value::Struct(_, fields) | Value::Entry(fields) => fields[*index].clone(),
                _ => unreachable!("only structs and map entries have fields"),
            },
            ExprKind::Try(value) => match self.eval(value)? {
                Value::Variant(_, 0, values) => values[0].clone(),
                // `None` and `Err` look the same in every type.
                nothing => return Err(Stop::Return(nothing)),
            },
            ExprKind::Match { subject, arms } => return self.match_expr(subject, arms),
            ExprKind::Local(local) => self.get(*local),
            ExprKind::Constant(id) => self.constants[id.0].clone(),
            ExprKind::Negate(value) => match self.eval(value)? {
                Value::Int(value) => match value.checked_neg() {
                    Some(result) => Value::Int(result),
                    None => return Err(panics::negation(value, span).into()),
                },
                Value::Float(value) => Value::Float(-value),
                _ => unreachable!("the checker allows only numbers here"),
            },
            ExprKind::Not(value) => Value::Bool(!self.condition(value)?),
            ExprKind::Binary { op, left, right } => match op {
                BinaryOp::And => Value::Bool(self.condition(left)? && self.condition(right)?),
                BinaryOp::Or => Value::Bool(self.condition(left)? || self.condition(right)?),
                _ => {
                    let left = self.eval(left)?;
                    let right = self.eval(right)?;
                    crate::operators::operate(*op, &left, &right, span)?
                }
            },
            ExprKind::CallFunction { function, args } => {
                let args = self.values(args)?;
                return self.call_function(*function, args, span);
            }
            ExprKind::CallBuiltIn { function, args } => {
                let args = self.values(args)?;
                return self.call_built_in(*function, args, span);
            }
            ExprKind::CallValue { callee, args } => {
                let callee = self.eval(callee)?;
                let args = self.values(args)?;
                return self.call_value(&callee, args, span);
            }
            ExprKind::Function(id) => Value::function(Function::Named(*id)),
            ExprKind::BuiltIn(function) => Value::function(Function::BuiltIn(*function)),
            ExprKind::VariantFunction(index) => {
                let Type::Function(_, result) = &expr.ty else {
                    unreachable!("a variant with values is a function");
                };
                Value::function(Function::of_variant(owner(result), *index))
            }
            ExprKind::Closure(code) => self.closure(code),
            ExprKind::Block(block) => return self.block(block),
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => {
                if self.condition(condition)? {
                    return self.block(then);
                }
                match otherwise {
                    Some(otherwise) => return self.eval(otherwise),
                    None => Value::Unit,
                }
            }
            ExprKind::Return(value) => {
                let value = match value {
                    Some(value) => self.eval(value)?,
                    None => Value::Unit,
                };
                return Err(Stop::Return(value));
            }
            ExprKind::Break => return Err(Stop::Break),
            ExprKind::Continue => return Err(Stop::Continue),
            ExprKind::CallMethod {
                method,
                receiver,
                args,
            } => {
                let receiver = self.eval(receiver)?;
                let args = self.values(args)?;
                return self.method(*method, receiver, args, span);
            }
            ExprKind::ChangeInPlace {
                method,
                place,
                args,
            } => return self.change_in_place(*method, place, args, span),
        })
    }

    /// Works out values from left to right.
    pub fn values(&mut self, exprs: &[Expr]) -> Run<Vec<Value>> {
        exprs.iter().map(|expr| self.eval(expr)).collect()
    }

    pub fn condition(&mut self, expr: &Expr) -> Run<bool> {
        match self.eval(expr)? {
            Value::Bool(value) => Ok(value),
            _ => unreachable!("the checker allows only a Bool here"),
        }
    }

    pub fn int(&mut self, expr: &Expr) -> Run<i64> {
        match self.eval(expr)? {
            Value::Int(value) => Ok(value),
            _ => unreachable!("the checker allows only an Int here"),
        }
    }

    /// `"a {b} c"`. Each value becomes text before the next one is worked out.
    fn interpolation(&mut self, parts: &[Expr]) -> Run<Value> {
        let mut text = String::new();
        for part in parts {
            match &part.kind {
                ExprKind::String(part) => text.push_str(part),
                _ => {
                    let value = self.eval(part)?;
                    text.push_str(&self.text(&value, part.span)?);
                }
            }
        }
        Ok(Value::string(text))
    }
}

/// What the variants of a type belong to.
pub(crate) fn owner(ty: &Type) -> Owner {
    match ty {
        Type::Option(_) => Owner::Option,
        Type::Result(..) => Owner::Result,
        Type::Enum(id) => Owner::of_enum(*id),
        _ => unreachable!("only these types have variants"),
    }
}

/// What a function gives back, however it came to its end.
pub(crate) fn returned(result: Run<Value>) -> Run<Value> {
    match result {
        Err(Stop::Return(value)) => Ok(value),
        result => result,
    }
}

/// The smaller one of two numbers, and then the bigger one. -0.0 is smaller
/// than 0.0, and if one of them is NaN, both answers are.
fn in_order(a: &Value, b: &Value) -> (Value, Value) {
    let is_first_smaller = match (a, b) {
        (Value::Int(a), Value::Int(b)) => a < b,
        (Value::Float(a), Value::Float(b)) => {
            if a.is_nan() || b.is_nan() {
                return (Value::Float(f64::NAN), Value::Float(f64::NAN));
            }
            a < b || (a == b && a.is_sign_negative())
        }
        _ => unreachable!("the checker allows only numbers here"),
    };
    match is_first_smaller {
        true => (a.clone(), b.clone()),
        false => (b.clone(), a.clone()),
    }
}
