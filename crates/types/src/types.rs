//! The types that values can have.

/// The number of a struct in [`Program::structs`](crate::tree::Program).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StructId(pub usize);

/// The number of an enum in [`Program::enums`](crate::tree::Program).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnumId(pub usize);

/// The number of a function in [`Program::functions`](crate::tree::Program).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FunctionId(pub usize);

/// The number of a constant in [`Program::constants`](crate::tree::Program).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConstantId(pub usize);

/// The number of a variable in [`Function::locals`](crate::tree::Function).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalId(pub usize);

/// The number of a type that isn't known yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnknownId(pub(crate) usize);

/// A type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    /// `Int`
    Int,
    /// `Float`
    Float,
    /// `Bool`
    Bool,
    /// `String`
    String,
    /// `Unit`
    Unit,
    /// `Array<T>`
    Array(Box<Type>),
    /// `Map<K, V>`
    Map(Box<Type>, Box<Type>),
    /// `MapEntry<K, V>`: one key of a map with its value. It acts like a
    /// struct with the fields `key` and `value`.
    MapEntry(Box<Type>, Box<Type>),
    /// `Option<T>`
    Option(Box<Type>),
    /// `Result<T, E>`
    Result(Box<Type>, Box<Type>),
    /// `fn(A, B) -> C`
    Function(Vec<Type>, Box<Type>),
    /// A struct of the program.
    Struct(StructId),
    /// An enum of the program.
    Enum(EnumId),
    /// The type of code that never gets to its end, such as `return`. It fits
    /// everywhere, because no value ever arrives.
    Never,
    /// Not known yet. Only while a function is checked, never in its tree.
    Unknown(UnknownId),
    /// Something is wrong here, and that is already reported. It fits
    /// everywhere, so that one mistake gives one error. Never in a tree.
    Error,
}

impl Type {
    /// The types directly inside this one.
    pub fn parts(&self) -> Vec<&Type> {
        match self {
            Type::Array(item) | Type::Option(item) => vec![item],
            Type::Result(value, error) => vec![value, error],
            Type::Map(key, value) | Type::MapEntry(key, value) => vec![key, value],
            Type::Function(params, result) => params.iter().chain([&**result]).collect(),
            _ => Vec::new(),
        }
    }

    /// Whether values of this type can be the keys of a map.
    pub fn is_key(&self) -> bool {
        matches!(self, Type::String | Type::Int | Type::Bool)
    }

    /// Whether an error was already reported, or no value ever arrives. Then
    /// there is nothing more to say about it.
    pub(crate) fn is_settled(&self) -> bool {
        matches!(self, Type::Error | Type::Never)
    }
}

/// The types that every program has, and how many types go in their `< >`.
pub(crate) const BUILT_IN: &[(&str, usize)] = &[
    ("Int", 0),
    ("Float", 0),
    ("Bool", 0),
    ("String", 0),
    ("Unit", 0),
    ("Array", 1),
    ("Option", 1),
    ("Result", 2),
    ("Map", 2),
    ("MapEntry", 2),
];
