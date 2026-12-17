//! The functions and methods that every program has.
//!
//! Each one has its type written down the way Nawia writes it. `T` and `E` are
//! the types inside the receiver, as in `Array<T>`. `U` and `F` can be any type.

use std::collections::HashMap;

use nawia_syntax::ast::{self, ItemKind, TypeKind};
use nawia_syntax::parse;

use crate::Type;

/// What a method or function needs from a type, apart from its shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Needs {
    Nothing,
    /// The values get printed.
    Printing,
    /// The values get compared with `==`.
    Equality,
    /// The values get compared with `<`.
    Order,
    /// The values are `Int`s or `Float`s.
    Numbers,
    /// The values are `String`s.
    Text,
}

/// Facts about a method.
#[derive(Debug)]
pub(crate) struct MethodInfo {
    pub method: Method,
    /// The type before the dot, without what is in its `< >`.
    receiver: &'static str,
    pub name: &'static str,
    signature: &'static str,
    pub needs: Needs,
    /// Whether it changes the value before the dot.
    pub changes: bool,
}

macro_rules! methods {
    ($($method:ident $receiver:literal $name:literal $signature:literal
        $(needs $needs:ident)? $(changes $changes:literal)?;)*) => {
        /// A method that every program has.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Method {
            $(
                #[doc = concat!("`", $receiver, ".", $name, "`: `", $signature, "`")]
                $method,
            )*
        }

        impl Method {
            /// Its name in a program.
            pub fn name(self) -> &'static str {
                match self {
                    $(Method::$method => $name,)*
                }
            }
        }

        pub(crate) const METHODS: &[MethodInfo] = &[$(
            MethodInfo {
                method: Method::$method,
                receiver: $receiver,
                name: $name,
                signature: $signature,
                needs: [$(Needs::$needs,)? Needs::Nothing][0],
                changes: [$($changes,)? false][0],
            },
        )*];
    };
}

methods! {
    ToString "" "to_string" "fn() -> String" needs Printing;

    IntAbs "Int" "abs" "fn() -> Int";
    IntPow "Int" "pow" "fn(Int) -> Int";
    IntToFloat "Int" "to_float" "fn() -> Float";

    FloatAbs "Float" "abs" "fn() -> Float";
    FloatFloor "Float" "floor" "fn() -> Float";
    FloatCeil "Float" "ceil" "fn() -> Float";
    FloatRound "Float" "round" "fn() -> Float";
    FloatTrunc "Float" "trunc" "fn() -> Float";
    FloatSqrt "Float" "sqrt" "fn() -> Float";
    FloatPow "Float" "pow" "fn(Float) -> Float";
    FloatExp "Float" "exp" "fn() -> Float";
    FloatLn "Float" "ln" "fn() -> Float";
    FloatSin "Float" "sin" "fn() -> Float";
    FloatCos "Float" "cos" "fn() -> Float";
    FloatTan "Float" "tan" "fn() -> Float";
    FloatAtan2 "Float" "atan2" "fn(Float) -> Float";
    FloatIsNan "Float" "is_nan" "fn() -> Bool";
    FloatToInt "Float" "to_int" "fn() -> Int";
    FloatToFixed "Float" "to_fixed" "fn(Int) -> String";

    StringLength "String" "length" "fn() -> Int";
    StringIsEmpty "String" "is_empty" "fn() -> Bool";
    StringChars "String" "chars" "fn() -> Array<String>";
    StringSlice "String" "slice" "fn(Int, Int) -> String";
    StringContains "String" "contains" "fn(String) -> Bool";
    StringStartsWith "String" "starts_with" "fn(String) -> Bool";
    StringEndsWith "String" "ends_with" "fn(String) -> Bool";
    StringIndexOf "String" "index_of" "fn(String) -> Option<Int>";
    StringSplit "String" "split" "fn(String) -> Array<String>";
    StringTrim "String" "trim" "fn() -> String";
    StringReplace "String" "replace" "fn(String, String) -> String";
    StringRepeat "String" "repeat" "fn(Int) -> String";
    StringToUpper "String" "to_upper" "fn() -> String";
    StringToLower "String" "to_lower" "fn() -> String";
    StringLines "String" "lines" "fn() -> Array<String>";
    StringParseInt "String" "parse_int" "fn() -> Option<Int>";
    StringParseFloat "String" "parse_float" "fn() -> Option<Float>";
    StringCodePoint "String" "code_point" "fn() -> Int";

    ArrayLength "Array" "length" "fn() -> Int";
    ArrayIsEmpty "Array" "is_empty" "fn() -> Bool";
    ArrayGet "Array" "get" "fn(Int) -> Option<T>";
    ArrayFirst "Array" "first" "fn() -> Option<T>";
    ArrayLast "Array" "last" "fn() -> Option<T>";
    ArrayPush "Array" "push" "fn(T)" changes true;
    ArrayPop "Array" "pop" "fn() -> Option<T>" changes true;
    ArrayInsert "Array" "insert" "fn(Int, T)" changes true;
    ArrayRemove "Array" "remove" "fn(Int)" changes true;
    ArrayClear "Array" "clear" "fn()" changes true;
    ArrayMap "Array" "map" "fn(fn(T) -> U) -> Array<U>";
    ArrayFilter "Array" "filter" "fn(fn(T) -> Bool) -> Array<T>";
    ArrayEach "Array" "each" "fn(fn(T))";
    ArrayFold "Array" "fold" "fn(U, fn(U, T) -> U) -> U";
    ArrayAny "Array" "any" "fn(fn(T) -> Bool) -> Bool";
    ArrayAll "Array" "all" "fn(fn(T) -> Bool) -> Bool";
    ArrayFind "Array" "find" "fn(fn(T) -> Bool) -> Option<T>";
    ArrayIndexOf "Array" "index_of" "fn(T) -> Option<Int>" needs Equality;
    ArrayContains "Array" "contains" "fn(T) -> Bool" needs Equality;
    ArraySlice "Array" "slice" "fn(Int, Int) -> Array<T>";
    ArrayConcat "Array" "concat" "fn(Array<T>) -> Array<T>";
    ArrayReversed "Array" "reversed" "fn() -> Array<T>";
    ArraySorted "Array" "sorted" "fn() -> Array<T>" needs Order;
    ArraySortedBy "Array" "sorted_by" "fn(fn(T, T) -> Bool) -> Array<T>";
    ArrayJoin "Array" "join" "fn(String) -> String" needs Text;

    OptionIsSome "Option" "is_some" "fn() -> Bool";
    OptionIsNone "Option" "is_none" "fn() -> Bool";
    OptionUnwrapOr "Option" "unwrap_or" "fn(T) -> T";
    OptionMap "Option" "map" "fn(fn(T) -> U) -> Option<U>";
    OptionAndThen "Option" "and_then" "fn(fn(T) -> Option<U>) -> Option<U>";
    OptionOkOr "Option" "ok_or" "fn(F) -> Result<T, F>";
    OptionExpect "Option" "expect" "fn(String) -> T";

    ResultIsOk "Result" "is_ok" "fn() -> Bool";
    ResultIsErr "Result" "is_err" "fn() -> Bool";
    ResultUnwrapOr "Result" "unwrap_or" "fn(T) -> T";
    ResultMap "Result" "map" "fn(fn(T) -> U) -> Result<U, E>";
    ResultMapErr "Result" "map_err" "fn(fn(E) -> F) -> Result<T, F>";
    ResultAndThen "Result" "and_then" "fn(fn(T) -> Result<U, E>) -> Result<U, E>";
    ResultOk "Result" "ok" "fn() -> Option<T>";
    ResultExpect "Result" "expect" "fn(String) -> T";
}

/// A function that every program has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltIn {
    /// Writes a value and a newline.
    Print,
    /// Stops the program.
    Panic,
    /// The smaller one of two numbers.
    Min,
    /// The bigger one of two numbers.
    Max,
}

impl BuiltIn {
    pub(crate) const NAMES: &[&str] = &["print", "panic", "min", "max"];

    pub(crate) fn called(name: &str) -> Option<BuiltIn> {
        Some(match name {
            "print" => BuiltIn::Print,
            "panic" => BuiltIn::Panic,
            "min" => BuiltIn::Min,
            "max" => BuiltIn::Max,
            _ => return None,
        })
    }

    /// Its name in a program.
    pub fn name(self) -> &'static str {
        match self {
            BuiltIn::Print => "print",
            BuiltIn::Panic => "panic",
            BuiltIn::Min => "min",
            BuiltIn::Max => "max",
        }
    }

    pub(crate) fn needs(self) -> Needs {
        match self {
            BuiltIn::Print => Needs::Printing,
            BuiltIn::Panic => Needs::Nothing,
            BuiltIn::Min | BuiltIn::Max => Needs::Numbers,
        }
    }

    /// The types of the parameters and of the result. `any` is the type that
    /// the caller can choose.
    pub(crate) fn types(self, any: Type) -> (Vec<Type>, Type) {
        match self {
            BuiltIn::Print => (vec![any], Type::Unit),
            BuiltIn::Panic => (vec![Type::String], Type::Never),
            BuiltIn::Min | BuiltIn::Max => (vec![any.clone(), any.clone()], any),
        }
    }
}

/// The name of a type without its `< >`, if methods can belong to it.
fn receiver(ty: &Type) -> &'static str {
    match ty {
        Type::Int => "Int",
        Type::Float => "Float",
        Type::String => "String",
        Type::Array(_) => "Array",
        Type::Option(_) => "Option",
        Type::Result(..) => "Result",
        // These have only the methods that every type has.
        _ => "",
    }
}

/// All methods of a type.
pub(crate) fn methods_of(ty: &Type) -> impl Iterator<Item = &'static MethodInfo> {
    let receiver = receiver(ty);
    (METHODS.iter()).filter(move |info| info.receiver.is_empty() || info.receiver == receiver)
}

impl MethodInfo {
    /// The types of the parameters and of the result, for a receiver of type
    /// `ty`. `fresh` makes a new unknown type.
    pub fn types(&self, ty: &Type, fresh: impl FnMut() -> Type) -> (Vec<Type>, Type) {
        let mut letters = HashMap::new();
        for (name, part) in ["T", "E"].into_iter().zip(ty.parts()) {
            letters.insert(name.to_string(), part.clone());
        }
        let mut reader = Reader { letters, fresh };
        match reader.read(&written_type(self.signature)) {
            Type::Function(params, result) => (params, *result),
            _ => unreachable!("a test checks that all signatures are functions"),
        }
    }
}

/// Reads a type that is written in Nawia.
fn written_type(code: &str) -> ast::Type {
    let mut parsed = parse(&format!("let a: {code} = 0"));
    match parsed.program.items.pop().map(|item| item.kind) {
        Some(ItemKind::Constant(ast::Constant { ty: Some(ty), .. })) => ty,
        _ => unreachable!("a test checks that all signatures can be read"),
    }
}

struct Reader<F> {
    letters: HashMap<String, Type>,
    fresh: F,
}

impl<F: FnMut() -> Type> Reader<F> {
    fn read(&mut self, ty: &ast::Type) -> Type {
        let (name, args) = match &ty.kind {
            TypeKind::Named { name, args } => (name.text.as_str(), args),
            TypeKind::Function { params, result } => {
                let params = params.iter().map(|param| self.read(param)).collect();
                let result = result.as_ref().map_or(Type::Unit, |ty| self.read(ty));
                return Type::Function(params, Box::new(result));
            }
            TypeKind::Error => unreachable!("a test checks that all signatures can be read"),
        };
        let mut part = |index: usize| Box::new(self.read(&args[index]));
        match name {
            "Int" => Type::Int,
            "Float" => Type::Float,
            "Bool" => Type::Bool,
            "String" => Type::String,
            "Array" => Type::Array(part(0)),
            "Option" => Type::Option(part(0)),
            "Result" => Type::Result(part(0), part(1)),
            letter => {
                let fresh = &mut self.fresh;
                (self.letters.entry(letter.to_string()).or_insert_with(fresh)).clone()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_signatures_can_be_read() {
        for info in METHODS {
            let ty = written_type(info.signature);
            let TypeKind::Function { .. } = ty.kind else {
                panic!("{}", info.signature);
            };
            let inside = Box::new(Type::Bool);
            let receiver = match info.receiver {
                "Array" => Type::Array(inside),
                "Option" => Type::Option(inside),
                "Result" => Type::Result(inside, Box::new(Type::Unit)),
                _ => Type::Int,
            };
            info.types(&receiver, || Type::Never);
        }
    }

    /// The table in the specification lists the same methods.
    #[test]
    fn the_specification_has_all_methods() {
        let spec = include_str!("../../../docs/SPEC.md");
        for info in METHODS.iter().filter(|info| !info.receiver.is_empty()) {
            let row = (spec.lines())
                .find(|line| {
                    let start = line.trim_start_matches("| `");
                    line.starts_with("| `")
                        && start.starts_with(info.receiver)
                        && line.contains("` `")
                })
                .expect("a row for each type");
            let name = format!("`{}", info.name);
            let cell = row.split(' ').find(|word| {
                word.strip_prefix(&name)
                    .is_some_and(|rest| rest.starts_with(['`', '(']))
            });
            let cell = cell.unwrap_or_else(|| panic!("{}.{}", info.receiver, info.name));
            assert_eq!(cell.ends_with('*'), info.changes, "{cell}");
        }
    }
}
