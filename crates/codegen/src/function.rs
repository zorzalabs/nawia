//! The code of one function.
//!
//! WebAssembly is a stack machine: code for `a + b` puts `a` on the stack, then
//! `b`, and then an instruction takes both and leaves the sum. So the code of an
//! expression is the code of its parts, in the order in which they run.

use std::ops::ControlFlow;

use nawia_diagnostics::Diagnostic;
use nawia_types::tree::{BinaryOp, Block, Expr, ExprKind, Function, Stmt, StmtKind};
use nawia_types::{BuiltIn, ConstantId, FunctionId, LocalId, Method, Type};
use wasm_encoder::{BlockType, Instruction as I, ValType};

use crate::{Context, value_type};

/// The finished code of a function, without the `end` behind it.
pub(crate) struct Code {
    /// The variables that aren't parameters.
    pub locals: Vec<ValType>,
    pub instructions: Vec<I<'static>>,
}

/// Whether the code goes on. After `Break`, such as behind a `return`, nothing
/// can run until the surrounding frame ends, so no more code is needed there.
/// WebAssembly then accepts the stack as it is, whatever should be on it.
pub(crate) type Flow = ControlFlow<()>;

/// The frames that `break` and `continue` leave.
struct Loop {
    exit: u32,
    next: u32,
}

/// Variables for maths with checks, which needs its numbers more than once.
#[derive(Clone, Copy)]
pub(crate) struct Scratch {
    pub a: u32,
    pub b: u32,
    pub result: u32,
}

pub(crate) struct Builder<'c, 'p> {
    pub context: &'c mut Context<'p>,
    /// The number of each Nawia variable in WebAssembly, if it has a value.
    variables: Vec<Option<u32>>,
    params: u32,
    locals: Vec<ValType>,
    scratch: Option<Scratch>,
    instructions: Vec<I<'static>>,
    /// How many frames (`block`, `loop` and `if`) are open.
    frames: u32,
    loops: Vec<Loop>,
}

impl<'c, 'p> Builder<'c, 'p> {
    /// For code outside of the functions of the program.
    pub fn empty(context: &'c mut Context<'p>) -> Self {
        Builder {
            context,
            variables: Vec::new(),
            params: 0,
            locals: Vec::new(),
            scratch: None,
            instructions: Vec::new(),
            frames: 0,
            loops: Vec::new(),
        }
    }

    pub fn new(context: &'c mut Context<'p>, function: &Function) -> Self {
        let mut builder = Builder::empty(context);
        builder.variables.resize(function.locals.len(), None);
        // The parameters have the first numbers.
        for param in &function.params {
            if value_type(&function.locals[param.0].ty).is_some() {
                builder.variables[param.0] = Some(builder.params);
                builder.params += 1;
            }
        }
        for (index, local) in function.locals.iter().enumerate() {
            if function.params.contains(&LocalId(index)) {
                continue;
            }
            if let Some(ty) = value_type(&local.ty) {
                builder.variables[index] = Some(builder.variable(ty));
            }
        }
        builder
    }

    /// The code of a whole function.
    pub fn function(mut self, function: &Function) -> Code {
        let _ = self.block(&function.body);
        self.finish()
    }

    pub fn finish(self) -> Code {
        Code {
            locals: self.locals,
            instructions: self.instructions,
        }
    }

    /// The code that works out a constant.
    pub fn constant(&mut self, id: ConstantId, value: &Expr) {
        let flow = self.expr(value);
        if let (Some(global), true) = (self.context.globals[id.0], flow.is_continue()) {
            self.add(I::GlobalSet(global));
        }
    }

    pub fn call(&mut self, function: FunctionId) {
        let index = self.context.index(function);
        self.add(I::Call(index));
    }

    // Small steps.

    pub fn add(&mut self, instruction: I<'static>) {
        self.instructions.push(instruction);
    }

    pub fn add_all<const N: usize>(&mut self, instructions: [I<'static>; N]) {
        self.instructions.extend(instructions);
    }

    /// A new variable.
    fn variable(&mut self, ty: ValType) -> u32 {
        self.locals.push(ty);
        self.params + self.locals.len() as u32 - 1
    }

    pub fn scratch(&mut self) -> Scratch {
        if let Some(scratch) = self.scratch {
            return scratch;
        }
        let scratch = Scratch {
            a: self.variable(ValType::I64),
            b: self.variable(ValType::I64),
            result: self.variable(ValType::I64),
        };
        *self.scratch.insert(scratch)
    }

    /// Puts the address of a message on the stack.
    pub fn message(&mut self, message: &Diagnostic) {
        let address = self.context.messages.add(message);
        self.add(I::I32Const(address));
    }

    /// Starts a frame and gives back its number.
    pub fn open(&mut self, frame: I<'static>) -> u32 {
        self.add(frame);
        self.frames += 1;
        self.frames
    }

    pub fn close(&mut self) {
        self.add(I::End);
        self.frames -= 1;
    }

    /// How a jump names a frame: 0 is the innermost one.
    fn distance(&self, frame: u32) -> u32 {
        self.frames - frame
    }

    /// Marks a spot that can't be reached.
    fn unreachable(&mut self) -> Flow {
        self.add(I::Unreachable);
        Flow::Break(())
    }

    fn get(&mut self, local: LocalId) {
        if let Some(variable) = self.variables[local.0] {
            self.add(I::LocalGet(variable));
        }
    }

    fn set(&mut self, local: LocalId) {
        if let Some(variable) = self.variables[local.0] {
            self.add(I::LocalSet(variable));
        }
    }

    // Statements.

    /// Leaves the value of the block on the stack.
    fn block(&mut self, block: &Block) -> Flow {
        for statement in &block.statements {
            self.statement(statement)?;
        }
        if let Some(value) = &block.value {
            self.expr(value)?;
        }
        match block.ty {
            Type::Never => self.unreachable(),
            _ => Flow::Continue(()),
        }
    }

    fn statement(&mut self, statement: &Stmt) -> Flow {
        match &statement.kind {
            StmtKind::Let {
                local: Some(local),
                value,
            } => {
                self.expr(value)?;
                self.set(*local);
            }
            StmtKind::Let { local: None, value } | StmtKind::Expr(value) => self.dropped(value)?,
            StmtKind::Assign { place, op, value } => {
                if !place.steps.is_empty() {
                    return self.unreachable();
                }
                match op {
                    None => self.expr(value)?,
                    Some(op) => {
                        // The old value waits on the stack.
                        self.get(place.local);
                        self.expr(value)?;
                        self.operator(*op, &place.ty, value, statement.span);
                    }
                }
                self.set(place.local);
            }
            StmtKind::While {
                never_ends,
                condition,
                body,
            } => {
                let exit = self.open(I::Block(BlockType::Empty));
                let next = self.open(I::Loop(BlockType::Empty));
                self.loops.push(Loop { exit, next });
                let _ = self.while_round(condition, body);
                self.loops.pop();
                self.close();
                self.close();
                if *never_ends {
                    return self.unreachable();
                }
            }
            StmtKind::ForRange {
                local,
                start,
                end,
                inclusive,
                body,
            } => {
                let number = self.variable(ValType::I64);
                let last = self.variable(ValType::I64);
                self.expr(start)?;
                self.add(I::LocalSet(number));
                self.expr(end)?;
                self.add(I::LocalSet(last));
                self.range(*local, number, last, *inclusive, body);
            }
            StmtKind::For { .. } => return self.unreachable(),
        }
        Flow::Continue(())
    }

    /// Runs an expression and throws its value away.
    fn dropped(&mut self, value: &Expr) -> Flow {
        self.expr(value)?;
        if value_type(&value.ty).is_some() {
            self.add(I::Drop);
        }
        Flow::Continue(())
    }

    /// One round of a `while`. The frames of the loop are open.
    fn while_round(&mut self, condition: &Expr, body: &Block) -> Flow {
        let Loop { exit, next } = self.loops[self.loops.len() - 1];
        self.expr(condition)?;
        self.add(I::I32Eqz);
        self.add(I::BrIf(self.distance(exit)));
        self.block(body)?;
        self.add(I::Br(self.distance(next)));
        Flow::Break(())
    }

    /// Runs `body` with each number from the variable `number` up to `last`.
    fn range(
        &mut self,
        local: Option<LocalId>,
        number: u32,
        last: u32,
        is_inclusive: bool,
        body: &Block,
    ) {
        let exit = self.open(I::Block(BlockType::Empty));
        let round = self.open(I::Loop(BlockType::Empty));
        self.add_all([I::LocalGet(number), I::LocalGet(last)]);
        self.add(match is_inclusive {
            true => I::I64GtS,
            false => I::I64GeS,
        });
        self.add(I::BrIf(self.distance(exit)));
        if let Some(variable) = local.and_then(|local| self.variables[local.0]) {
            self.add_all([I::LocalGet(number), I::LocalSet(variable)]);
        }
        // `continue` leaves this frame, and so comes to the next number.
        let next = self.open(I::Block(BlockType::Empty));
        self.loops.push(Loop { exit, next });
        let _ = self.block(body);
        self.loops.pop();
        self.close();
        if is_inclusive {
            // The last number can be the biggest Int, which has none after it.
            self.add_all([I::LocalGet(number), I::LocalGet(last), I::I64Eq]);
            self.add(I::BrIf(self.distance(exit)));
        }
        self.add_all([I::LocalGet(number), I::I64Const(1), I::I64Add]);
        self.add(I::LocalSet(number));
        self.add(I::Br(self.distance(round)));
        self.close();
        self.close();
    }

    // Expressions.

    /// Leaves the value of an expression on the stack.
    pub fn expr(&mut self, expr: &Expr) -> Flow {
        self.value(expr)?;
        match expr.ty {
            Type::Never => self.unreachable(),
            _ => Flow::Continue(()),
        }
    }

    fn value(&mut self, expr: &Expr) -> Flow {
        match &expr.kind {
            ExprKind::Int(value) => self.add(I::I64Const(*value)),
            ExprKind::Float(value) => self.add(I::F64Const((*value).into())),
            ExprKind::Bool(value) => self.add(I::I32Const((*value).into())),
            ExprKind::Unit => {}
            ExprKind::Local(local) => self.get(*local),
            ExprKind::Constant(id) => {
                if let Some(global) = self.context.globals[id.0] {
                    self.add(I::GlobalGet(global));
                }
            }
            ExprKind::Negate(value) => self.negate(value, expr.span)?,
            ExprKind::Not(value) => {
                self.expr(value)?;
                self.add(I::I32Eqz);
            }
            ExprKind::Binary { op, left, right } => {
                self.expr(left)?;
                match op {
                    BinaryOp::And => {
                        self.open(I::If(BlockType::Result(ValType::I32)));
                        let _ = self.expr(right);
                        self.add_all([I::Else, I::I32Const(0)]);
                        self.close();
                    }
                    BinaryOp::Or => {
                        self.open(I::If(BlockType::Result(ValType::I32)));
                        self.add_all([I::I32Const(1), I::Else]);
                        let _ = self.expr(right);
                        self.close();
                    }
                    _ => {
                        self.expr(right)?;
                        self.operator(*op, &left.ty, right, expr.span);
                    }
                }
            }
            ExprKind::CallFunction { function, args } => {
                for arg in args {
                    self.expr(arg)?;
                }
                self.call(*function);
            }
            ExprKind::CallBuiltIn { function, args } => {
                for arg in args {
                    self.expr(arg)?;
                }
                self.built_in(*function, &args[0].ty)?;
            }
            ExprKind::CallMethod {
                method, receiver, ..
            } => {
                self.expr(receiver)?;
                match method {
                    Method::IntToFloat => self.add(I::F64ConvertI64S),
                    Method::FloatSqrt => self.add(I::F64Sqrt),
                    _ => return self.unreachable(),
                }
            }
            ExprKind::Block(block) => self.block(block)?,
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => {
                self.expr(condition)?;
                self.open(I::If(match value_type(&expr.ty) {
                    Some(ty) => BlockType::Result(ty),
                    None => BlockType::Empty,
                }));
                let _ = self.block(then);
                if let Some(otherwise) = otherwise {
                    self.add(I::Else);
                    let _ = self.expr(otherwise);
                }
                self.close();
            }
            ExprKind::Return(value) => {
                if let Some(value) = value {
                    self.expr(value)?;
                }
                self.add(I::Return);
                return Flow::Break(());
            }
            ExprKind::Break | ExprKind::Continue => {
                let around = self.loops.last().expect("the checker wants a loop here");
                let frame = match expr.kind {
                    ExprKind::Break => around.exit,
                    _ => around.next,
                };
                self.add(I::Br(self.distance(frame)));
                return Flow::Break(());
            }
            // `support.rs` stops programs with anything else. Such values can
            // still have a variable, as in `let text: String = return`, but
            // code that uses it can never run.
            _ => return self.unreachable(),
        }
        Flow::Continue(())
    }

    /// Calls a function that every program has. Its arguments have the type
    /// `ty` and are on the stack.
    fn built_in(&mut self, function: BuiltIn, ty: &Type) -> Flow {
        let runtime = &self.context.runtime;
        match (function, ty) {
            (BuiltIn::Print, Type::Int) => self.add(I::Call(runtime.print_int)),
            (BuiltIn::Print, Type::Float) => self.add(I::Call(runtime.print_float)),
            (BuiltIn::Print, Type::Bool) => self.add(I::Call(runtime.print_bool)),
            (BuiltIn::Print, Type::Unit) => self.add(I::Call(runtime.print_unit)),
            // These know about NaN and -0.0, just as Nawia wants it.
            (BuiltIn::Min, Type::Float) => self.add(I::F64Min),
            (BuiltIn::Max, Type::Float) => self.add(I::F64Max),
            (BuiltIn::Min | BuiltIn::Max, Type::Int) => {
                let Scratch { a, b, .. } = self.scratch();
                self.add_all([I::LocalSet(b), I::LocalSet(a)]);
                // `select` takes the first value if the condition is true.
                self.add_all(match function {
                    BuiltIn::Min => [I::LocalGet(a), I::LocalGet(b)],
                    _ => [I::LocalGet(b), I::LocalGet(a)],
                });
                self.add_all([I::LocalGet(a), I::LocalGet(b), I::I64LtS, I::Select]);
            }
            _ => return self.unreachable(),
        }
        Flow::Continue(())
    }
}
