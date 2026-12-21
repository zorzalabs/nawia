//! The code of one function.
//!
//! WebAssembly is a stack machine: code for `a + b` puts `a` on the stack, then
//! `b`, and then an instruction takes both and leaves the sum. So the code of an
//! expression is the code of its parts, in the order in which they run.

use std::collections::HashMap;
use std::ops::ControlFlow;

use nawia_diagnostics::Diagnostic;
use nawia_types::tree::{BinaryOp, Block, Expr, ExprKind, Function, Stmt, StmtKind};
use nawia_types::{BuiltIn, ConstantId, FunctionId, LocalId, Method, Type};
use wasm_encoder::{BlockType, Instruction as I, ValType};

use crate::Context;
use crate::closures::Callee;
use crate::helpers::Helper;
use crate::layout::{Layout, reference};
use crate::reach::{self, During, Root};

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

/// What happens with the value of an expression. It matters for arrays and
/// structs, which have a flag that says whether two places may hold the same
/// object. See "Values with copy on write" in the design.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Use {
    /// It is kept somewhere. If it comes out of a variable or out of another
    /// value, two places hold it from now on, so it gets the flag.
    Keep,
    /// It is only looked at, right now, as the array in `xs[0]`.
    Peek,
    /// The function gives it back. A variable of its own ends here, so the
    /// value just moves on.
    Move,
}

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

/// Where a variable of the program lives.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Variable {
    /// Its type is `()`, so it needs no place.
    Nothing,
    /// In a variable of WebAssembly.
    Plain(u32, ValType),
    /// A `var` that a closure shares with the code around it. The variable of
    /// WebAssembly holds an object with one field, and both sides know it.
    Boxed {
        local: u32,
        /// The type of the object.
        ty: u32,
        /// The type of what is in it.
        value: ValType,
    },
}

pub(crate) struct Builder<'c, 'p> {
    pub context: &'c mut Context<'p>,
    /// The function of the program that the code belongs to. It knows the
    /// types of the variables.
    pub function: Option<&'p Function>,
    pub variables: HashMap<LocalId, Variable>,
    /// The variables that a closure got from the code around it. They live on
    /// when it ends.
    pub captures: Vec<LocalId>,
    /// The variables of a `for` whose items got no flag. Their values belong
    /// to the array, so they can't just move on when the function ends.
    pub lent: Vec<LocalId>,
    /// What `return` gives back.
    pub result: Type,
    pub params: u32,
    locals: Vec<ValType>,
    /// Variables for values in the middle of some work, which nobody needs
    /// right now.
    spare: HashMap<ValType, Vec<u32>>,
    scratch: Option<Scratch>,
    instructions: Vec<I<'static>>,
    /// How many frames (`block`, `loop` and `if`) are open.
    frames: u32,
    loops: Vec<Loop>,
}

impl<'c, 'p> Builder<'c, 'p> {
    /// For code outside of the functions of the program. It has this many
    /// parameters.
    pub fn empty(context: &'c mut Context<'p>, params: u32) -> Self {
        Builder {
            context,
            function: None,
            variables: HashMap::new(),
            captures: Vec::new(),
            lent: Vec::new(),
            result: Type::Unit,
            params,
            locals: Vec::new(),
            spare: HashMap::new(),
            scratch: None,
            instructions: Vec::new(),
            frames: 0,
            loops: Vec::new(),
        }
    }

    pub fn new(context: &'c mut Context<'p>, function: &'p Function) -> Self {
        let mut builder = Builder::empty(context, 0);
        builder.function = Some(function);
        builder.result = function.result.clone();
        builder.take_params(&function.params);
        builder
    }

    /// For the code of a function of the program: the parameters that it
    /// only borrows may come in without the flag while the caller still
    /// holds them, so they can't just move on when the function ends.
    pub fn borrow_params(&mut self, function: FunctionId) {
        let params = &self.context.program.functions[function.0].params;
        let lends = &self.context.lends[function.0];
        let borrowed = params.iter().zip(lends).filter(|(_, is_lent)| **is_lent);
        self.lent.extend(borrowed.map(|(param, _)| *param));
    }

    /// Gives the next parameters of WebAssembly to these variables.
    pub fn take_params(&mut self, params: &[LocalId]) {
        for &param in params {
            if let Some(value) = self.value_type(&self.local_type(param)) {
                let variable = Variable::Plain(self.params, value);
                self.variables.insert(param, variable);
                self.params += 1;
            }
        }
    }

    /// The code of a whole function.
    pub fn function(mut self, function: &Function) -> Code {
        let _ = self.block(&function.body, Use::Move);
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

    pub fn instructions_from(&mut self, instructions: Vec<I<'static>>) {
        self.instructions.extend(instructions);
    }

    pub fn add_all<const N: usize>(&mut self, instructions: [I<'static>; N]) {
        self.instructions.extend(instructions);
    }

    pub fn value_type(&mut self, ty: &Type) -> Option<ValType> {
        self.context.layout.value(ty)
    }

    /// The type of a frame that leaves a value of this type.
    pub fn block_type(&mut self, ty: &Type) -> BlockType {
        match self.value_type(ty) {
            Some(ty) => BlockType::Result(ty),
            None => BlockType::Empty,
        }
    }

    /// A new variable of WebAssembly.
    pub fn local(&mut self, ty: ValType) -> u32 {
        self.locals.push(ty);
        self.params + self.locals.len() as u32 - 1
    }

    /// A variable for a value in the middle of some work. Give it back with
    /// [`free`](Self::free) when the work is done.
    pub fn temp(&mut self, ty: ValType) -> u32 {
        match self.spare.get_mut(&ty).and_then(Vec::pop) {
            Some(local) => local,
            None => self.local(ty),
        }
    }

    pub fn free(&mut self, ty: ValType, local: u32) {
        self.spare.entry(ty).or_default().push(local);
    }

    pub fn scratch(&mut self) -> Scratch {
        if let Some(scratch) = self.scratch {
            return scratch;
        }
        let scratch = Scratch {
            a: self.local(ValType::I64),
            b: self.local(ValType::I64),
            result: self.local(ValType::I64),
        };
        *self.scratch.insert(scratch)
    }

    /// Puts the address of a message on the stack.
    pub fn message(&mut self, message: &Diagnostic) {
        let address = self.context.messages.add(message);
        self.add(I::I32Const(address));
    }

    /// Calls a function that the compiler writes itself.
    pub fn help(&mut self, helper: Helper) {
        let function = self.context.helper(helper);
        self.add(I::Call(function));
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
    pub fn distance(&self, frame: u32) -> u32 {
        self.frames - frame
    }

    /// Marks a spot that can't be reached.
    pub fn unreachable(&mut self) -> Flow {
        self.add(I::Unreachable);
        Flow::Break(())
    }

    /// Runs `body` with the numbers from 0 up to the one in `count`, which is
    /// not included. `index` holds the number of the round.
    pub fn count_up(&mut self, index: u32, count: u32, body: impl FnOnce(&mut Self)) {
        self.add_all([I::I32Const(0), I::LocalSet(index)]);
        let exit = self.open(I::Block(BlockType::Empty));
        let round = self.open(I::Loop(BlockType::Empty));
        self.add_all([I::LocalGet(index), I::LocalGet(count), I::I32GeU]);
        self.add(I::BrIf(self.distance(exit)));
        body(self);
        self.add_all([I::LocalGet(index), I::I32Const(1), I::I32Add]);
        self.add(I::LocalSet(index));
        self.add(I::Br(self.distance(round)));
        self.close();
        self.close();
    }

    // Variables of the program.

    pub fn local_type(&self, local: LocalId) -> Type {
        let function = self.function.expect("only functions have variables");
        function.locals[local.0].ty.clone()
    }

    /// Where a variable lives. It gets its place when it is first needed.
    pub fn variable(&mut self, local: LocalId) -> Variable {
        if let Some(&variable) = self.variables.get(&local) {
            return variable;
        }
        let function = self.function.expect("only functions have variables");
        let declared = &function.locals[local.0];
        let variable = match self.value_type(&declared.ty) {
            None => Variable::Nothing,
            Some(value) if declared.is_mutable && declared.is_captured => {
                let ty = self.context.layout.boxed(value);
                Variable::Boxed {
                    local: self.local(reference(ty)),
                    ty,
                    value,
                }
            }
            Some(value) => Variable::Plain(self.local(value), value),
        };
        self.variables.insert(local, variable);
        variable
    }

    /// Whether the variable ends together with this function.
    fn is_own(&mut self, local: LocalId) -> bool {
        matches!(self.variable(local), Variable::Plain(..))
            && !self.captures.contains(&local)
            && !self.lent.contains(&local)
    }

    /// Puts the value of a variable on the stack.
    pub fn read(&mut self, local: LocalId) {
        match self.variable(local) {
            Variable::Nothing => {}
            Variable::Plain(local, _) => self.add(I::LocalGet(local)),
            Variable::Boxed { local, ty, .. } => {
                self.add(I::LocalGet(local));
                self.add(field_get(ty, 0));
            }
        }
    }

    /// Makes a variable out of the value on the stack. Each time that a `let`
    /// runs, this is another one, so closures from different rounds of a loop
    /// don't share it.
    pub fn declare(&mut self, local: LocalId) {
        match self.variable(local) {
            Variable::Nothing => {}
            Variable::Plain(local, _) => self.add(I::LocalSet(local)),
            Variable::Boxed { local, ty, .. } => {
                self.add_all([I::StructNew(ty), I::LocalSet(local)]);
            }
        }
    }

    /// Has to come before the code of a value that [`write`](Self::write) then
    /// gives to the variable.
    pub fn before_write(&mut self, local: LocalId) {
        if let Variable::Boxed { local, .. } = self.variable(local) {
            self.add(I::LocalGet(local));
        }
    }

    pub fn write(&mut self, local: LocalId) {
        match self.variable(local) {
            Variable::Nothing => {}
            Variable::Plain(local, _) => self.add(I::LocalSet(local)),
            Variable::Boxed { ty, .. } => self.add(field_set(ty, 0)),
        }
    }

    /// Sets the flag of the array or struct on the stack: from now on, two
    /// places may hold it. Other values need no flag, because they never
    /// change.
    pub fn mark(&mut self, ty: &Type) {
        if !Layout::is_flagged(ty) {
            return;
        }
        let Some(value @ ValType::Ref(object)) = self.value_type(ty) else {
            unreachable!("arrays and structs are objects");
        };
        let wasm_encoder::HeapType::Concrete(object) = object.heap_type else {
            unreachable!("they have types of their own");
        };
        let temp = self.temp(value);
        self.add_all([I::LocalTee(temp), I::I32Const(1)]);
        self.add(field_set(object, crate::layout::SHARED));
        self.add(I::LocalGet(temp));
        self.free(value, temp);
    }

    // Statements.

    /// Leaves the value of the block on the stack.
    pub fn block(&mut self, block: &Block, how: Use) -> Flow {
        for statement in &block.statements {
            self.statement(statement)?;
        }
        if let Some(value) = &block.value {
            self.eval(value, how)?;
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
                self.declare(*local);
            }
            StmtKind::Let { local: None, value } | StmtKind::Expr(value) => self.dropped(value)?,
            StmtKind::Assign { place, op, value } => {
                self.assign(place, *op, value, statement.span)?;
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
                let number = self.local(ValType::I64);
                let last = self.local(ValType::I64);
                self.expr(start)?;
                self.add(I::LocalSet(number));
                self.expr(end)?;
                self.add(I::LocalSet(last));
                self.range(*local, number, last, *inclusive, body);
            }
            StmtKind::For { local, array, body } => self.for_each(*local, array, body)?,
        }
        Flow::Continue(())
    }

    /// Runs an expression and throws its value away.
    fn dropped(&mut self, value: &Expr) -> Flow {
        self.eval(value, Use::Peek)?;
        if self.value_type(&value.ty).is_some() {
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
        self.block(body, Use::Peek)?;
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
        if let Some(local) = local {
            self.add(I::LocalGet(number));
            self.declare(local);
        }
        self.round(exit, body);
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

    /// The body of a `for`. `break` goes to the end of the frame `exit`.
    pub fn round(&mut self, exit: u32, body: &Block) {
        // `continue` leaves this frame, and so comes to the next round.
        let next = self.open(I::Block(BlockType::Empty));
        self.loops.push(Loop { exit, next });
        let _ = self.block(body, Use::Peek);
        self.loops.pop();
        self.close();
    }

    // Expressions.

    /// Leaves the value of an expression on the stack, to be kept somewhere.
    pub fn expr(&mut self, expr: &Expr) -> Flow {
        self.eval(expr, Use::Keep)
    }

    /// Leaves the value of an expression on the stack.
    pub fn eval(&mut self, expr: &Expr, how: Use) -> Flow {
        self.value(expr, how)?;
        match expr.ty {
            Type::Never => self.unreachable(),
            _ => Flow::Continue(()),
        }
    }

    /// Works out a value that is only looked at once the expressions in
    /// `then` have run. If one of them could change it on the way, it is
    /// kept after all, so that it gets the flag.
    pub fn eval_before(&mut self, expr: &Expr, then: &[Expr]) -> Flow {
        let how = self.held(expr, During::Call(then));
        self.eval(expr, how)
    }

    /// How to read a value that is held while other code runs, as the array
    /// of a `for` is while its body runs. If that code can change the value
    /// in place, it has to be kept, so that it gets the flag and the change
    /// makes a copy. Otherwise looking is enough, and later changes still
    /// work in place. See `reach.rs`.
    pub fn held(&mut self, expr: &Expr, during: During) -> Use {
        if let During::Call(args) = during {
            let is_quiet = |arg: &Expr| is_calm(arg) && !matches!(arg.ty, Type::Function(..));
            if args.iter().all(is_quiet) {
                return Use::Peek;
            }
        }
        let local = match reach::root(expr) {
            // Something else: `if a { xs } else { ys }` or a call.
            None => return Use::Keep,
            Some(Root::Constant) => return Use::Peek,
            Some(Root::Local(local)) => local,
        };
        let is_shared = match self.variable(local) {
            Variable::Nothing => return Use::Peek,
            Variable::Plain(..) => false,
            Variable::Boxed { .. } => true,
        };
        match reach::can_change(local, is_shared, during) {
            true => Use::Keep,
            false => Use::Peek,
        }
    }

    /// How to read the argument with this number for a function of the
    /// program. A function that only borrows its parameter holds the value
    /// just while it runs, so looking is enough, and the caller can still
    /// change the value in place afterwards. It has to be kept after all if
    /// something can change it during the call: an argument further to the
    /// right, or a closure that shares the variable.
    fn passed(&mut self, function: FunctionId, number: usize, args: &[Expr]) -> Use {
        if !self.context.lends[function.0][number] {
            return Use::Keep;
        }
        let local = match reach::root(&args[number]) {
            None => return Use::Keep,
            Some(Root::Constant) => return Use::Peek,
            Some(Root::Local(local)) => local,
        };
        let later = During::Call(&args[number + 1..]);
        match self.variable(local) {
            Variable::Nothing => Use::Peek,
            // The function may call a closure that changes the variable.
            Variable::Boxed { .. } => Use::Keep,
            Variable::Plain(..) if reach::can_change(local, false, later) => Use::Keep,
            Variable::Plain(..) => Use::Peek,
        }
    }

    fn value(&mut self, expr: &Expr, how: Use) -> Flow {
        match &expr.kind {
            ExprKind::Int(value) => self.add(I::I64Const(*value)),
            ExprKind::Float(value) => self.add(I::F64Const((*value).into())),
            ExprKind::Bool(value) => self.add(I::I32Const((*value).into())),
            ExprKind::Unit => {}
            ExprKind::Local(local) => {
                self.read(*local);
                let is_moved = how == Use::Move && self.is_own(*local);
                if how != Use::Peek && !is_moved {
                    self.mark(&expr.ty);
                }
            }
            ExprKind::Constant(id) => {
                if let Some(global) = self.context.globals[id.0] {
                    self.add(I::GlobalGet(global));
                }
                if how != Use::Peek {
                    self.mark(&expr.ty);
                }
            }
            ExprKind::Negate(value) => self.negate(value, expr.span)?,
            ExprKind::Not(value) => {
                self.expr(value)?;
                self.add(I::I32Eqz);
            }
            ExprKind::Binary { op, left, right } => match op {
                BinaryOp::And => {
                    self.expr(left)?;
                    self.open(I::If(BlockType::Result(ValType::I32)));
                    let _ = self.expr(right);
                    self.add_all([I::Else, I::I32Const(0)]);
                    self.close();
                }
                BinaryOp::Or => {
                    self.expr(left)?;
                    self.open(I::If(BlockType::Result(ValType::I32)));
                    self.add_all([I::I32Const(1), I::Else]);
                    let _ = self.expr(right);
                    self.close();
                }
                _ => {
                    self.eval_before(left, std::slice::from_ref(right))?;
                    self.eval(right, Use::Peek)?;
                    self.operator(*op, &left.ty, right, expr.span);
                }
            },
            ExprKind::CallFunction { function, args } => {
                for (number, arg) in args.iter().enumerate() {
                    let how = self.passed(*function, number, args);
                    self.eval(arg, how)?;
                }
                self.call(*function);
            }
            ExprKind::CallBuiltIn { function, args } => {
                self.built_in(*function, args, expr.span)?;
            }
            ExprKind::Block(block) => self.block(block, how)?,
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => {
                self.expr(condition)?;
                let ty = self.block_type(&expr.ty);
                self.open(I::If(ty));
                let _ = self.block(then, how);
                if let Some(otherwise) = otherwise {
                    self.add(I::Else);
                    let _ = self.eval(otherwise, how);
                }
                self.close();
            }
            ExprKind::Return(value) => {
                if let Some(value) = value {
                    self.eval(value, Use::Move)?;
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
            _ => return self.other_value(expr, how),
        }
        Flow::Continue(())
    }

    /// Calls a function that every program has.
    fn built_in(
        &mut self,
        function: BuiltIn,
        args: &[Expr],
        span: nawia_diagnostics::Span,
    ) -> Flow {
        if function == BuiltIn::Panic {
            return self.panic_with(&args[0], span);
        }
        for arg in args {
            self.eval(arg, Use::Peek)?;
        }
        self.built_in_call(function, &args[0].ty);
        Flow::Continue(())
    }

    /// Calls a function that every program has. Its arguments have the type
    /// `ty` and are on the stack.
    pub fn built_in_call(&mut self, function: BuiltIn, ty: &Type) {
        match (function, ty) {
            (BuiltIn::Print, _) => self.print(ty),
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
            _ => unreachable!("the checker allows `{}` only on numbers", function.name()),
        }
    }
}

/// Whether an expression changes nothing and calls nothing, so that a value
/// that was looked up before it is still the same after it.
fn is_calm(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::String(_)
        | ExprKind::Unit
        | ExprKind::Local(_)
        | ExprKind::Constant(_)
        | ExprKind::Function(_) => true,
        ExprKind::Negate(value) | ExprKind::Not(value) => is_calm(value),
        ExprKind::Field { base, .. } => is_calm(base),
        ExprKind::Binary { left, right, .. } => is_calm(left) && is_calm(right),
        ExprKind::Index { base, index } => is_calm(base) && is_calm(index),
        _ => false,
    }
}

pub(crate) fn field_get(ty: u32, field: u32) -> I<'static> {
    I::StructGet {
        struct_type_index: ty,
        field_index: field,
    }
}

pub(crate) fn field_set(ty: u32, field: u32) -> I<'static> {
    I::StructSet {
        struct_type_index: ty,
        field_index: field,
    }
}

// Values that are objects, and calls of methods.
impl Builder<'_, '_> {
    fn other_value(&mut self, expr: &Expr, how: Use) -> Flow {
        match &expr.kind {
            ExprKind::String(text) => {
                self.string(text);
                Flow::Continue(())
            }
            ExprKind::Interpolation(parts) => self.interpolation(parts),
            ExprKind::Struct(fields) => self.struct_literal(fields, &expr.ty),
            ExprKind::Variant { index, values } => self.variant(*index, values, &expr.ty),
            ExprKind::Field { base, index } => self.field(base, *index, &expr.ty, how),
            ExprKind::Function(id) => {
                self.function_value(Callee::Function(*id), &expr.ty);
                Flow::Continue(())
            }
            ExprKind::VariantFunction(index) => {
                self.function_value(Callee::Variant(*index), &expr.ty);
                Flow::Continue(())
            }
            ExprKind::BuiltIn(function) => {
                self.function_value(Callee::BuiltIn(*function), &expr.ty);
                Flow::Continue(())
            }
            ExprKind::Closure(closure) => {
                self.closure(closure, &expr.ty, expr.span);
                Flow::Continue(())
            }
            ExprKind::CallValue { callee, args } => self.call_value(callee, args, expr.span),
            ExprKind::Try(value) => self.question(value),
            ExprKind::Match { subject, arms } => self.match_expr(subject, arms, &expr.ty, how),
            ExprKind::Array(items) => self.array_literal(items, &expr.ty),
            ExprKind::Map(entries) => self.map_literal(entries, &expr.ty),
            ExprKind::Index { base, index } => self.index(base, index, expr, how),
            ExprKind::ChangeInPlace {
                method,
                place,
                args,
            } => self.change_in_place(*method, place, args, expr.span),
            ExprKind::CallMethod {
                method,
                receiver,
                args,
            } => self.method(*method, receiver, args, expr),
            // Everything else is in `value`.
            _ => unreachable!("{:?} has its code further up", expr.kind),
        }
    }

    /// Calls a method that only looks at the value before the dot. `expr` is
    /// the whole call.
    fn method(&mut self, method: Method, receiver: &Expr, args: &[Expr], expr: &Expr) -> Flow {
        match (&receiver.ty, method) {
            (_, Method::ToString) => {
                self.eval(receiver, Use::Peek)?;
                self.as_text(&receiver.ty);
            }
            (Type::Int | Type::Float, _) => {
                return self.number_method(method, receiver, args, expr.span);
            }
            // These two need only what all arrays have in common.
            (_, Method::ArrayLength | Method::MapLength) => {
                self.array_length(receiver)?;
                self.add(I::I64ExtendI32U);
            }
            (_, Method::ArrayIsEmpty | Method::MapIsEmpty) => {
                self.array_length(receiver)?;
                self.add(I::I32Eqz);
            }
            (Type::String, _) => return self.string_method(method, receiver, args, expr.span),
            (Type::Array(_), _) => return self.array_method(method, receiver, args, expr),
            (Type::Map(..), _) => return self.map_method(method, receiver, args, expr),
            (Type::Option(_) | Type::Result(..), _) => {
                return self.option_method(method, receiver, args, &expr.ty, expr.span);
            }
            // `support.rs` stops programs that call any other method.
            _ => unreachable!("`{}` can't be compiled yet", method.name()),
        }
        Flow::Continue(())
    }
}
