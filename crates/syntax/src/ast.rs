//! The syntax tree: what the parser makes out of the tokens.
//!
//! It follows the grammar in `docs/SPEC.md` §10. Every node has a span. Code
//! that the parser couldn't understand becomes an error node. It is already
//! reported then, so later stages must not complain about it again.

use nawia_diagnostics::Span;

/// A whole file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    /// The declarations. Functions, structs and enums that were declared in
    /// the wrong place are here too, so that uses of them don't give errors.
    pub items: Vec<Item>,
}

/// A name and where it is written.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    /// The name. Empty if it is missing.
    pub text: String,
    /// Where it is.
    pub span: Span,
}

impl Name {
    /// Whether the name is missing in the source. That is already reported.
    pub fn is_missing(&self) -> bool {
        self.text.is_empty()
    }
}

/// A declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// What it declares.
    pub kind: ItemKind,
    /// All of it, without its documentation.
    pub span: Span,
}

/// The kinds of declarations.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    /// `fn add(a: Int, b: Int) -> Int { a + b }`
    Function(Function),
    /// `struct Point { x: Float, y: Float }`
    Struct(Struct),
    /// `enum Shape { Circle(Point, Float), Empty }`
    Enum(Enum),
    /// `let width = 40` outside of functions
    Constant(Constant),
}

/// A function with a name.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// What it is called.
    pub name: Name,
    /// The parameters.
    pub params: Vec<Field>,
    /// The type after `->`. Without one the result is `Unit`.
    pub result: Option<Type>,
    /// The code.
    pub body: Block,
}

/// A name with a type: a parameter, or a field of a struct.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// What it is called.
    pub name: Name,
    /// Its type.
    pub ty: Type,
}

/// A struct declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Struct {
    /// What it is called.
    pub name: Name,
    /// The fields.
    pub fields: Vec<Field>,
}

/// An enum declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Enum {
    /// What it is called.
    pub name: Name,
    /// The variants.
    pub variants: Vec<Variant>,
}

/// One variant of an enum declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    /// What it is called.
    pub name: Name,
    /// The types of the values it holds.
    pub types: Vec<Type>,
    /// The name and the types.
    pub span: Span,
}

/// A `let` outside of functions.
#[derive(Debug, Clone, PartialEq)]
pub struct Constant {
    /// What it is called.
    pub name: Name,
    /// The type, if it is written.
    pub ty: Option<Type>,
    /// The value.
    pub value: Expr,
}

/// A type as it is written.
#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    /// What is written.
    pub kind: TypeKind,
    /// Where it is.
    pub span: Span,
}

/// The kinds of types.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    /// `Int`, `Array<Int>`
    Named {
        /// The name before the `<`.
        name: Name,
        /// The types between `<` and `>`.
        args: Vec<Type>,
    },
    /// `fn(Int) -> Bool`
    Function {
        /// The types of the parameters.
        params: Vec<Type>,
        /// The type after `->`.
        result: Option<Box<Type>>,
    },
    /// Not understood, and already reported.
    Error,
}

/// `{ ... }`
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The statements, without the last expression.
    pub statements: Vec<Stmt>,
    /// The expression at the end, which is the value of the block.
    pub value: Option<Box<Expr>>,
    /// All of it, with the braces.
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
    /// `let x = 1` or `var x = 1`
    Let {
        /// Whether it is a `var`.
        mutable: bool,
        /// The name, or `_`.
        name: Binding,
        /// The type, if it is written.
        ty: Option<Type>,
        /// The value.
        value: Expr,
    },
    /// `x = 1` or `x += 1`
    Assign {
        /// What gets the new value: a name, or a field or element of one. An
        /// error node if it was something else.
        target: Expr,
        /// The operator of `+=` and the like.
        op: Option<BinaryOp>,
        /// The new value, or the right side of the operator.
        value: Expr,
    },
    /// `while a { b }`
    While {
        /// The condition.
        condition: Expr,
        /// What is repeated.
        body: Block,
    },
    /// `for a in b { c }`
    For {
        /// The names between `for` and `in`.
        names: ForNames,
        /// What it walks through.
        iterable: Iterable,
        /// What is repeated.
        body: Block,
    },
    /// An expression whose value isn't used.
    Expr(Expr),
    /// Not understood, and already reported.
    Error,
}

/// A name for a value, or `_` for "not needed".
#[derive(Debug, Clone, PartialEq)]
pub enum Binding {
    /// A name.
    Name(Name),
    /// `_`
    Ignore(Span),
}

impl Binding {
    /// Where it is.
    pub fn span(&self) -> Span {
        match self {
            Binding::Name(name) => name.span,
            Binding::Ignore(span) => *span,
        }
    }
}

/// What stands between `for` and `in`.
#[derive(Debug, Clone, PartialEq)]
pub enum ForNames {
    /// `for x in`
    One(Binding),
    /// `for (k, v) in`, for the entries of a map
    Entry(Binding, Binding),
}

/// What a `for` loop walks through.
#[derive(Debug, Clone, PartialEq)]
pub enum Iterable {
    /// `0..10` or `0..=10`
    Range {
        /// The first number.
        start: Expr,
        /// The last number, or the one after it.
        end: Expr,
        /// Whether `end` is included, as in `..=`.
        inclusive: bool,
    },
    /// Anything else. It has to be an array.
    Value(Expr),
}

/// An expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    /// What it computes.
    pub kind: ExprKind,
    /// All of it.
    pub span: Span,
}

/// The kinds of expressions.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    /// `42`. It is negative only for the smallest `Int`, which has to be read
    /// together with its `-`, because without it the number doesn't fit.
    Int(i64),
    /// `3.14`
    Float(f64),
    /// `"hello {name}"`
    String(Vec<StringPart>),
    /// `true` or `false`
    Bool(bool),
    /// `()`
    Unit,
    /// A variable, function or constant.
    Name(String),
    /// A variant of an enum: `None` or `Json.Null`.
    Variant {
        /// The enum, if it is written.
        enum_name: Option<Name>,
        /// The variant.
        name: Name,
    },
    /// `Point { x: 1.0, y: 2.0 }`
    Struct {
        /// The struct.
        name: Name,
        /// The fields in the order they are written.
        fields: Vec<(Name, Expr)>,
    },
    /// `[1, 2]`
    Array(Vec<Expr>),
    /// `["a": 1]` or `[:]`
    Map(Vec<(Expr, Expr)>),
    /// `(a)`. Kept so that the formatter can put the parentheses back, and
    /// because `(a.f)(x)` always calls the field `f`.
    Paren(Box<Expr>),
    /// `-a` or `!a`
    Unary {
        /// What to do.
        op: UnaryOp,
        /// With what.
        operand: Box<Expr>,
    },
    /// `a + b`
    Binary {
        /// What to do.
        op: BinaryOp,
        /// Where the operator is.
        op_span: Span,
        /// The left side.
        left: Box<Expr>,
        /// The right side.
        right: Box<Expr>,
    },
    /// `f(a, b)`. With a dot call such as `a.f(b)`, the callee is a `Field`.
    Call {
        /// What is called.
        callee: Box<Expr>,
        /// The values it gets.
        args: Vec<Expr>,
    },
    /// `a[i]`
    Index {
        /// The array or map.
        base: Box<Expr>,
        /// The position or key.
        index: Box<Expr>,
    },
    /// `a.b`
    Field {
        /// The value before the dot.
        base: Box<Expr>,
        /// The name after the dot.
        name: Name,
    },
    /// `a?`
    Try(Box<Expr>),
    /// `{ ... }`
    Block(Block),
    /// `if a { b } else { c }`
    If {
        /// The condition.
        condition: Box<Expr>,
        /// What happens if it is true.
        then: Block,
        /// A `Block` or another `If`.
        otherwise: Option<Box<Expr>>,
    },
    /// `match a { ... }`
    Match {
        /// The value that is looked at.
        subject: Box<Expr>,
        /// The cases.
        arms: Vec<Arm>,
    },
    /// `fn(x) { x + 1 }`
    Closure {
        /// The names of the parameters, and their types if they are written.
        params: Vec<(Name, Option<Type>)>,
        /// The type after `->`. Without one it is worked out.
        result: Option<Type>,
        /// The code.
        body: Block,
    },
    /// `return` or `return a`
    Return(Option<Box<Expr>>),
    /// `break`
    Break,
    /// `continue`
    Continue,
    /// Not understood, and already reported. Holds the parts that did make
    /// sense, because the names in them count as used.
    Error(Vec<Expr>),
}

/// A part of a string.
#[derive(Debug, Clone, PartialEq)]
pub enum StringPart {
    /// Text, with the escapes already replaced.
    Text(String),
    /// The code between `{` and `}`.
    Code(Expr),
}

/// An operator with one operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    /// `-`
    Negate,
    /// `!`
    Not,
}

impl UnaryOp {
    /// How it is written.
    pub fn symbol(self) -> &'static str {
        match self {
            UnaryOp::Negate => "-",
            UnaryOp::Not => "!",
        }
    }
}

/// An operator with two operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `%`
    Remainder,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `<`
    Less,
    /// `<=`
    LessEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterEqual,
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `&&`
    And,
    /// `||`
    Or,
}

impl BinaryOp {
    /// How it is written.
    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Multiply => "*",
            BinaryOp::Divide => "/",
            BinaryOp::Remainder => "%",
            BinaryOp::Add => "+",
            BinaryOp::Subtract => "-",
            BinaryOp::Less => "<",
            BinaryOp::LessEqual => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterEqual => ">=",
            BinaryOp::Equal => "==",
            BinaryOp::NotEqual => "!=",
            BinaryOp::And => "&&",
            BinaryOp::Or => "||",
        }
    }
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
    /// All of it, without the comma.
    pub span: Span,
}

/// A pattern in a `match`.
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    /// What it matches.
    pub kind: PatternKind,
    /// All of it.
    pub span: Span,
}

/// The kinds of patterns.
#[derive(Debug, Clone, PartialEq)]
pub enum PatternKind {
    /// `_`
    Wildcard,
    /// A name for whatever is there.
    Name(String),
    /// `42` or `-1`
    Int(i64),
    /// `"hi"`
    String(String),
    /// `true` or `false`
    Bool(bool),
    /// `1..10` or `1..=10`
    Range {
        /// The first number.
        start: i64,
        /// The last number, or the one after it.
        end: i64,
        /// Whether `end` is included, as in `..=`.
        inclusive: bool,
    },
    /// `Circle(p, r)`, `None` or `Json.Null`
    Variant {
        /// The enum, if it is written.
        enum_name: Option<Name>,
        /// The variant.
        name: Name,
        /// The patterns for the values in it.
        args: Vec<Pattern>,
    },
    /// `Point { x: 0.0, y, .. }`
    Struct {
        /// The struct.
        name: Name,
        /// The fields. Without a pattern, `y` is short for `y: y`.
        fields: Vec<(Name, Option<Pattern>)>,
        /// Whether it ends with `..`, so that other fields may be left out.
        rest: bool,
    },
    /// `A | B`
    Or(Vec<Pattern>),
    /// Not understood, and already reported.
    Error,
}
