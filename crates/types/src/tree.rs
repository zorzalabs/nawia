//! The typed tree: what the checker makes out of a correct program.
//!
//! Every name is resolved and every expression has its type, so a backend never
//! has to look anything up or guess.

use std::rc::Rc;

use nawia_diagnostics::Span;
pub use nawia_syntax::ast::BinaryOp;

use crate::{BuiltIn, ConstantId, FunctionId, LocalId, Method, Type};

/// A whole program without mistakes.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// The structs.
    pub structs: Vec<Struct>,
    /// The enums.
    pub enums: Vec<Enum>,
    /// The functions.
    pub functions: Vec<Function>,
    /// The constants.
    pub constants: Vec<Constant>,
    /// The order in which the constants have to be worked out, so that each one
    /// comes after those that it uses.
    pub constant_order: Vec<ConstantId>,
    /// Where the program starts.
    pub main: Option<FunctionId>,
}

/// A struct declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Struct {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// Its fields, in the order of the declaration.
    pub fields: Vec<Field>,
    /// The program's own `to_string` for it, see [`Enum::to_string`].
    pub to_string: Option<FunctionId>,
}

/// A field of a struct.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// Its type.
    pub ty: Type,
}

/// An enum declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Enum {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// Its variants, in the order of the declaration.
    pub variants: Vec<Variant>,
    /// The program's own `to_string` for it. Whenever a value of this type
    /// becomes text, this has to be called, also if the value is inside of
    /// another one, as in `print([shape])`. Only `shape.to_string()` is already
    /// turned into a plain call.
    pub to_string: Option<FunctionId>,
}

/// A variant of an enum.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    /// What it is called.
    pub name: String,
    /// Where it is declared, with its types.
    pub span: Span,
    /// The types of the values in it.
    pub types: Vec<Type>,
}

/// A `let` outside of functions.
#[derive(Debug, Clone, PartialEq)]
pub struct Constant {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// Its value. It contains no calls and no variables.
    pub value: Expr,
}

/// A function with a name.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// The parameters.
    pub params: Vec<LocalId>,
    /// The type of the result.
    pub result: Type,
    /// All variables in it, with the parameters and with the variables of the
    /// closures in it.
    pub locals: Vec<Local>,
    /// The code.
    pub body: Block,
}

/// A variable, a parameter, or a name in a pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    /// What it is called.
    pub name: String,
    /// Where it is declared.
    pub span: Span,
    /// Its type.
    pub ty: Type,
    /// Whether it is a `var`.
    pub is_mutable: bool,
    /// Whether a closure uses it from outside. A captured `var` is shared, so
    /// it needs a place of its own in memory.
    pub is_captured: bool,
}

/// `{ ... }`
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// What it does.
    pub statements: Vec<Stmt>,
    /// Its value. Without one it is `()`, unless the type is
    /// [`Never`](Type::Never).
    pub value: Option<Box<Expr>>,
    /// The type of the value.
    pub ty: Type,
    /// All of it.
    pub span: Span,
}

/// A statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    /// What it does.
    pub kind: StmtKind,
    /// All of it.
    pub span: Span,
}

/// The kinds of statements.
#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// `let x = 1` and `var x = 1`
    Let {
        /// What gets the value. `None` for `let _ = ...`.
        local: Option<LocalId>,
        /// The value.
        value: Expr,
    },
    /// `x = 1` and `x += 1`
    Assign {
        /// What gets the new value.
        place: Place,
        /// The operator of `+=` and the like.
        op: Option<BinaryOp>,
        /// The new value, or the right side of the operator.
        value: Expr,
    },
    /// `while a { b }`
    While {
        /// Whether it is a `while true` without a `break`. Then the code after
        /// it can't be reached, and the block around it has the type `Never`.
        never_ends: bool,
        /// The condition.
        condition: Expr,
        /// What is repeated.
        body: Block,
    },
    /// `for i in a..b { c }`
    ForRange {
        /// The number in each round. `None` for `_`.
        local: Option<LocalId>,
        /// The first number.
        start: Expr,
        /// The last number, or the one after it.
        end: Expr,
        /// Whether `end` is included.
        inclusive: bool,
        /// What is repeated.
        body: Block,
    },
    /// `for x in xs { a }`. `for (k, v) in entries { a }` is this too: the
    /// item is a variable that the program can't see, and the body starts
    /// with `let k = item.key` and `let v = item.value`.
    For {
        /// The item in each round. `None` for `_`.
        local: Option<LocalId>,
        /// The array.
        array: Expr,
        /// What is repeated.
        body: Block,
    },
    /// An expression. Its value is dropped.
    Expr(Expr),
}

/// Something that can get a new value: a `var`, or a part of one.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// The variable.
    pub local: LocalId,
    /// The way from the variable to the part.
    pub steps: Vec<Step>,
    /// The type of the part.
    pub ty: Type,
    /// All of it.
    pub span: Span,
}

/// One step from a value to a part of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Which part.
    pub kind: StepKind,
    /// The type of the part.
    pub ty: Type,
    /// From the start of the place to the end of this step.
    pub span: Span,
}

/// The kinds of steps.
#[derive(Debug, Clone, PartialEq)]
pub enum StepKind {
    /// The field with this number.
    Field(usize),
    /// The item at this position of an array.
    Index(Expr),
    /// The value of this key of a map. As the last step of `map[key] = value`
    /// it adds the key if the map doesn't have it. Anywhere else the key has
    /// to be there.
    Key(Expr),
}

/// An expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    /// What it computes.
    pub kind: ExprKind,
    /// The type of its value.
    pub ty: Type,
    /// All of it.
    pub span: Span,
}

/// The kinds of expressions.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    /// A whole number.
    Int(i64),
    /// A number with a fraction.
    Float(f64),
    /// `true` or `false`
    Bool(bool),
    /// Text without `{ }`.
    String(String),
    /// `()`
    Unit,
    /// `"a {b} c"`: the text of all the parts, one after the other.
    Interpolation(Vec<Expr>),
    /// `[a, b]`
    Array(Vec<Expr>),
    /// `["a": 1]`: the keys with their values, in the order in which they
    /// are written and worked out.
    Map(Vec<(Expr, Expr)>),
    /// A struct literal: the number of each field with its value, in the order
    /// in which they are worked out. The type says which struct it is.
    Struct(Vec<(usize, Expr)>),
    /// A variant of an enum. The type says which enum it is.
    Variant {
        /// The number of the variant. `Some` and `Ok` are 0, `None` and `Err`
        /// are 1.
        index: usize,
        /// The values in it.
        values: Vec<Expr>,
    },
    /// A variable.
    Local(LocalId),
    /// A constant.
    Constant(ConstantId),
    /// A function as a value.
    Function(FunctionId),
    /// A variant as a function that builds it. The result of the function type
    /// says which enum it is.
    VariantFunction(usize),
    /// A function that every program has, as a value.
    BuiltIn(BuiltIn),
    /// `-a`
    Negate(Box<Expr>),
    /// `!a`
    Not(Box<Expr>),
    /// `a + b`. Both sides have the same type.
    Binary {
        /// What to do. `&&` and `||` may skip the right side.
        op: BinaryOp,
        /// The left side.
        left: Box<Expr>,
        /// The right side.
        right: Box<Expr>,
    },
    /// Calls a function of the program.
    CallFunction {
        /// Which one.
        function: FunctionId,
        /// What it gets.
        args: Vec<Expr>,
    },
    /// Calls a function that every program has.
    CallBuiltIn {
        /// Which one.
        function: BuiltIn,
        /// What it gets.
        args: Vec<Expr>,
    },
    /// Calls a method that only looks at the value before the dot.
    CallMethod {
        /// Which one.
        method: Method,
        /// The value before the dot.
        receiver: Box<Expr>,
        /// What it gets in the `( )`.
        args: Vec<Expr>,
    },
    /// Calls a method that changes the array before the dot, such as `push`.
    ChangeInPlace {
        /// Which one.
        method: Method,
        /// What it changes.
        place: Place,
        /// What it gets in the `( )`.
        args: Vec<Expr>,
    },
    /// Calls a function that is a value.
    CallValue {
        /// The function.
        callee: Box<Expr>,
        /// What it gets.
        args: Vec<Expr>,
    },
    /// `a[i]` on an array, or `a[key]` on a map. The type of the base says
    /// which one it is.
    Index {
        /// The array or the map.
        base: Box<Expr>,
        /// The position or the key.
        index: Box<Expr>,
    },
    /// `a.b`: the field with this number. For a `MapEntry`, `key` is 0 and
    /// `value` is 1.
    Field {
        /// The struct or the entry.
        base: Box<Expr>,
        /// The number of the field.
        index: usize,
    },
    /// `a?` on an `Option` or a `Result`.
    Try(Box<Expr>),
    /// `{ ... }`
    Block(Block),
    /// `if a { b } else { c }`
    If {
        /// The condition.
        condition: Box<Expr>,
        /// What happens if it is true.
        then: Block,
        /// What happens if it is false.
        otherwise: Option<Box<Expr>>,
    },
    /// `match a { ... }`. One of the arms always fits.
    Match {
        /// The value that is looked at.
        subject: Box<Expr>,
        /// The cases.
        arms: Vec<Arm>,
    },
    /// `fn(x) { x + 1 }`
    Closure(Rc<Closure>),
    /// `return` with a value, or with `()`.
    Return(Option<Box<Expr>>),
    /// `break`
    Break,
    /// `continue`
    Continue,
}

/// The code of a closure. It is shared, because a closure is a value that can
/// live on after the code around it is done.
#[derive(Debug, Clone, PartialEq)]
pub struct Closure {
    /// The parameters.
    pub params: Vec<LocalId>,
    /// The variables from outside that it uses, also if only a closure inside
    /// of it uses them.
    pub captures: Vec<LocalId>,
    /// The code.
    pub body: Block,
}

/// One case of a `match`.
#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    /// What the value has to look like.
    pub pattern: Pattern,
    /// The condition after `if`.
    pub guard: Option<Expr>,
    /// The value of this case.
    pub body: Expr,
}

/// A pattern in a `match`.
#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    /// Anything.
    Any,
    /// Anything, and the variable gets it.
    Name(LocalId),
    /// This `Int`.
    Int(i64),
    /// An `Int` from the first to the last, both included.
    Range(i64, i64),
    /// This text.
    String(String),
    /// This `Bool`.
    Bool(bool),
    /// The variant with this number, and patterns for the values in it.
    Variant(usize, Vec<Pattern>),
    /// Patterns for some fields of a struct, by their numbers.
    Struct(Vec<(usize, Pattern)>),
    /// One of these. All of them give values to the same variables.
    Or(Vec<Pattern>),
}
