//! Finds out whether some code can change a value in place while somebody
//! else looks at it.
//!
//! A `for` walks over an array while its body runs, and methods like `map`
//! walk while a function runs. If that code changes the array, the walk must
//! not see it. The safe way is to give the array the flag for copy on write,
//! so that every change makes a copy. But the flag never goes back, so one
//! walk would make every later change of the array copy it too: a loop that
//! walks and then pushes would copy the whole array in each round.
//!
//! So the flag is given only if the code can get at the array at all. An
//! array without the flag is in one place only, the variable that the walk
//! found it in. Only a change that starts at this variable can change it in
//! place, and here we look for one.

use nawia_types::tree::{Block, Expr, ExprKind, Function, Place, StepKind, Stmt, StmtKind};
use nawia_types::{LocalId, Type};

/// Where a value comes from, if the code only reads it out of something.
pub(crate) enum Root {
    /// Out of a constant, or out of a part of one. It never changes.
    Constant,
    /// Out of a variable, or out of a part of one.
    Local(LocalId),
}

/// `xs`, `team.scores` and `grid[1]` come from a variable. A call or a
/// literal makes a value that nobody else can change.
pub(crate) fn root(expr: &Expr) -> Option<Root> {
    match &expr.kind {
        ExprKind::Constant(_) => Some(Root::Constant),
        ExprKind::Local(local) => Some(Root::Local(*local)),
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => root(base),
        _ => None,
    }
}

/// The code that runs while a value is held.
#[derive(Clone, Copy)]
pub(crate) enum During<'a> {
    /// The body of a loop.
    Body(&'a Block),
    /// What is in the `( )` of a method. First all of it is worked out, and
    /// then the method calls the functions among it.
    Call(&'a [Expr]),
}

/// Whether the code can change the value of this variable in place.
///
/// `is_shared` says that closures hold the variable too. Then any call may
/// run one of them, and we can't know what it does.
pub(crate) fn can_change(local: LocalId, is_shared: bool, during: During) -> bool {
    let mut search = Search::new(local, is_shared);
    match during {
        During::Body(body) => search.block(body),
        During::Call(args) => {
            for arg in args {
                // A closure that is written right here is looked through
                // like any other code. A function from somewhere else could
                // be a closure that holds the variable.
                let is_known = matches!(arg.kind, ExprKind::Closure(_));
                if is_shared && !is_known && matches!(arg.ty, Type::Function(..)) {
                    return true;
                }
                search.expr(arg);
            }
        }
    }
    search.found
}

/// Whether a function can give this parameter back as its result, just as
/// it came in: `fn same(xs: Array<Int>) -> Array<Int> { xs }`.
///
/// If it can't, the function only borrows the value. Whatever it keeps of it
/// (in a variable, in another value, in a closure) gets the flag at that
/// spot, as any value that a second place starts to hold. So the caller can
/// pass the value without the flag, and a loop that calls the function and
/// then pushes doesn't copy the array in every round.
///
/// A wrong "no" here costs nothing but a flag: the code of the function
/// treats such a parameter as borrowed, and marks it if it leaves after all.
pub(crate) fn gives_back(function: &Function, param: LocalId) -> bool {
    let mut search = Search::new(param, false);
    search.block(&function.body);
    search.is_returned || block_ends_in(&function.body, param)
}

/// Whether the value of the block can be the variable itself.
fn block_ends_in(block: &Block, local: LocalId) -> bool {
    (block.value.as_deref()).is_some_and(|value| ends_in(value, local))
}

/// Whether the value of the expression can be the variable itself, and not
/// something that was made or read out of it.
fn ends_in(expr: &Expr, local: LocalId) -> bool {
    match &expr.kind {
        ExprKind::Local(found) => *found == local,
        ExprKind::Block(block) => block_ends_in(block, local),
        ExprKind::If {
            then, otherwise, ..
        } => {
            block_ends_in(then, local)
                || (otherwise.as_deref()).is_some_and(|value| ends_in(value, local))
        }
        ExprKind::Match { arms, .. } => arms.iter().any(|arm| ends_in(&arm.body, local)),
        _ => false,
    }
}

struct Search {
    local: LocalId,
    is_shared: bool,
    found: bool,
    /// Whether a `return` of the function itself gives the variable back.
    is_returned: bool,
    /// How many closures are around the code that is looked at. A `return`
    /// in a closure ends only the closure.
    closures: u32,
}

impl Search {
    fn new(local: LocalId, is_shared: bool) -> Self {
        Search {
            local,
            is_shared,
            found: false,
            is_returned: false,
            closures: 0,
        }
    }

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
                // `xs = ys` gives the variable another value and leaves the
                // old one as it is. `xs[0] = 1` changes the value itself.
                if place.local == self.local && !place.steps.is_empty() {
                    self.found = true;
                }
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

    /// A call can run any closure, and a closure can change a variable that
    /// it shares.
    fn call(&mut self) {
        if self.is_shared {
            self.found = true;
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Array(parts) | ExprKind::Variant { values: parts, .. } => self.all(parts),
            // Making text out of a value can call a `to_string` of the
            // program.
            ExprKind::Interpolation(parts)
            | ExprKind::CallFunction { args: parts, .. }
            | ExprKind::CallBuiltIn { args: parts, .. } => {
                self.call();
                self.all(parts);
            }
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
            | ExprKind::Field { base: value, .. } => self.expr(value),
            ExprKind::Return(Some(value)) => {
                if self.closures == 0 && ends_in(value, self.local) {
                    self.is_returned = true;
                }
                self.expr(value);
            }
            ExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::CallMethod { receiver, args, .. } => {
                self.call();
                self.expr(receiver);
                self.all(args);
            }
            ExprKind::ChangeInPlace { place, args, .. } => {
                if place.local == self.local {
                    self.found = true;
                }
                self.place(place);
                self.all(args);
            }
            ExprKind::CallValue { callee, args } => {
                self.call();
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
            // It may never run, but looking into it is the safe side.
            ExprKind::Closure(closure) => {
                self.closures += 1;
                self.block(&closure.body);
                self.closures -= 1;
            }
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
