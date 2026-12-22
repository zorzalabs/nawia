//! The functions and methods that every program has.
//!
//! Each one has its type written down the way Nawia writes it. `T` and `E` are
//! the types inside the receiver, as in `Array<T>`, and `K` and `V` those of a
//! `Map<K, V>`. `U` and `F` can be any type.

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
    /// The values are the keys of a map.
    Keys,
}

/// Facts about a method. Everything that is said about the library, in the
/// checker, in the docs and in editors, comes from this one table.
#[derive(Debug)]
pub struct MethodInfo {
    /// Which one it is.
    pub method: Method,
    /// The type before the dot, without what is in its `< >`. It is empty
    /// for a method that every type has.
    pub receiver: &'static str,
    /// Its name in a program.
    pub name: &'static str,
    /// Its type, written the way Nawia writes it. `T` and `E` are the types
    /// inside the receiver (`K` and `V` for a map), `U` and `F` can be any
    /// type.
    pub signature: &'static str,
    /// What it does, in a sentence or two.
    pub doc: &'static str,
    pub(crate) needs: Needs,
    /// Whether it changes the value before the dot.
    pub changes: bool,
}

macro_rules! methods {
    ($($method:ident $receiver:literal $name:literal $signature:literal $doc:literal
        $(needs $needs:ident)? $(changes $changes:literal)?;)*) => {
        /// A method that every program has.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Method {
            $(
                #[doc = concat!("`", $receiver, ".", $name, "`: `", $signature, "`. ", $doc)]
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

        /// All methods of the library, type by type.
        pub const METHODS: &[MethodInfo] = &[$(
            MethodInfo {
                method: Method::$method,
                receiver: $receiver,
                name: $name,
                signature: $signature,
                doc: $doc,
                needs: [$(Needs::$needs,)? Needs::Nothing][0],
                changes: [$($changes,)? false][0],
            },
        )*];
    };
}

methods! {
    ToString "" "to_string" "fn() -> String"
        "The value as text, the way `print` shows it." needs Printing;

    IntAbs "Int" "abs" "fn() -> Int"
        "The number without its sign. Panics for the smallest Int, which has no positive twin.";
    IntPow "Int" "pow" "fn(Int) -> Int"
        "The number raised to this power: `2.pow(10)` is 1024. Panics if the result doesn't fit or the exponent is negative.";
    IntToFloat "Int" "to_float" "fn() -> Float"
        "The same number as a Float.";

    FloatAbs "Float" "abs" "fn() -> Float"
        "The number without its sign.";
    FloatFloor "Float" "floor" "fn() -> Float"
        "The nearest whole number that is not bigger.";
    FloatCeil "Float" "ceil" "fn() -> Float"
        "The nearest whole number that is not smaller.";
    FloatRound "Float" "round" "fn() -> Float"
        "The nearest whole number. A half goes away from zero.";
    FloatTrunc "Float" "trunc" "fn() -> Float"
        "The number without its fraction.";
    FloatSqrt "Float" "sqrt" "fn() -> Float"
        "The square root. NaN for a negative number.";
    FloatPow "Float" "pow" "fn(Float) -> Float"
        "The number raised to this power.";
    FloatExp "Float" "exp" "fn() -> Float"
        "The number e raised to this power.";
    FloatLn "Float" "ln" "fn() -> Float"
        "The natural logarithm. NaN for a negative number.";
    FloatSin "Float" "sin" "fn() -> Float"
        "The sine of an angle in radians.";
    FloatCos "Float" "cos" "fn() -> Float"
        "The cosine of an angle in radians.";
    FloatTan "Float" "tan" "fn() -> Float"
        "The tangent of an angle in radians.";
    FloatAtan2 "Float" "atan2" "fn(Float) -> Float"
        "`y.atan2(x)` is the angle of the point `(x, y)`, in radians from -pi to pi.";
    FloatIsNan "Float" "is_nan" "fn() -> Bool"
        "Whether the number is NaN, the result of maths that has no answer.";
    FloatToInt "Float" "to_int" "fn() -> Int"
        "The number without its fraction, as an Int. Panics on NaN and on numbers that don't fit.";
    FloatToFixed "Float" "to_fixed" "fn(Int) -> String"
        "The number as text with exactly this many digits behind the point, from 0 to 100.";

    StringLength "String" "length" "fn() -> Int"
        "How many characters the text has.";
    StringIsEmpty "String" "is_empty" "fn() -> Bool"
        "Whether the text has no characters.";
    StringChars "String" "chars" "fn() -> Array<String>"
        "The characters, each one as a String.";
    StringSlice "String" "slice" "fn(Int, Int) -> String"
        "The characters from the first position up to the second one, which is not included.";
    StringContains "String" "contains" "fn(String) -> Bool"
        "Whether the other text is somewhere in this one.";
    StringStartsWith "String" "starts_with" "fn(String) -> Bool"
        "Whether this text starts with the other one.";
    StringEndsWith "String" "ends_with" "fn(String) -> Bool"
        "Whether this text ends with the other one.";
    StringIndexOf "String" "index_of" "fn(String) -> Option<Int>"
        "The position of the first place where the other text starts, counted in characters.";
    StringSplit "String" "split" "fn(String) -> Array<String>"
        "The pieces between each separator. An empty separator gives the characters.";
    StringTrim "String" "trim" "fn() -> String"
        "The text without the white space at its start and its end.";
    StringReplace "String" "replace" "fn(String, String) -> String"
        "The text with every first text replaced by the second one.";
    StringRepeat "String" "repeat" "fn(Int) -> String"
        "The text this many times in a row.";
    StringToUpper "String" "to_upper" "fn() -> String"
        "The text in upper case.";
    StringToLower "String" "to_lower" "fn() -> String"
        "The text in lower case.";
    StringLines "String" "lines" "fn() -> Array<String>"
        "The lines of the text, without the newlines.";
    StringParseInt "String" "parse_int" "fn() -> Option<Int>"
        "The Int that the text spells, or `None` if it isn't one.";
    StringParseFloat "String" "parse_float" "fn() -> Option<Float>"
        "The Float that the text spells, or `None` if it isn't one.";
    StringCodePoint "String" "code_point" "fn() -> Int"
        "The Unicode number of the first character. Panics on an empty text.";

    ArrayLength "Array" "length" "fn() -> Int"
        "How many items the array has.";
    ArrayIsEmpty "Array" "is_empty" "fn() -> Bool"
        "Whether the array has no items.";
    ArrayGet "Array" "get" "fn(Int) -> Option<T>"
        "The item at this position, or `None` if there is none.";
    ArrayFirst "Array" "first" "fn() -> Option<T>"
        "The first item, or `None` if the array is empty.";
    ArrayLast "Array" "last" "fn() -> Option<T>"
        "The last item, or `None` if the array is empty.";
    ArrayPush "Array" "push" "fn(T)"
        "Adds an item at the end." changes true;
    ArrayPop "Array" "pop" "fn() -> Option<T>"
        "Takes the last item off and returns it, or `None` if the array is empty." changes true;
    ArrayInsert "Array" "insert" "fn(Int, T)"
        "Puts an item at this position. The items behind it move one step back." changes true;
    ArrayRemove "Array" "remove" "fn(Int)"
        "Takes out the item at this position. Panics if there is none." changes true;
    ArrayClear "Array" "clear" "fn()"
        "Takes out all items." changes true;
    ArrayMap "Array" "map" "fn(fn(T) -> U) -> Array<U>"
        "A new array with the result of the function for each item.";
    ArrayFilter "Array" "filter" "fn(fn(T) -> Bool) -> Array<T>"
        "A new array with the items for which the function says `true`.";
    ArrayEach "Array" "each" "fn(fn(T))"
        "Calls the function with each item.";
    ArrayFold "Array" "fold" "fn(U, fn(U, T) -> U) -> U"
        "Starts with a value and lets the function combine it with each item in turn.";
    ArrayAny "Array" "any" "fn(fn(T) -> Bool) -> Bool"
        "Whether the function says `true` for at least one item.";
    ArrayAll "Array" "all" "fn(fn(T) -> Bool) -> Bool"
        "Whether the function says `true` for every item.";
    ArrayFind "Array" "find" "fn(fn(T) -> Bool) -> Option<T>"
        "The first item for which the function says `true`, or `None`.";
    ArrayIndexOf "Array" "index_of" "fn(T) -> Option<Int>"
        "The position of the first item that is equal to this one, or `None`." needs Equality;
    ArrayContains "Array" "contains" "fn(T) -> Bool"
        "Whether an item is equal to this one." needs Equality;
    ArraySlice "Array" "slice" "fn(Int, Int) -> Array<T>"
        "The items from the first position up to the second one, which is not included.";
    ArrayConcat "Array" "concat" "fn(Array<T>) -> Array<T>"
        "A new array with the items of both.";
    ArrayReversed "Array" "reversed" "fn() -> Array<T>"
        "A new array with the items in the opposite order.";
    ArraySorted "Array" "sorted" "fn() -> Array<T>"
        "A new array with the items from small to big. Equal items stay in their order." needs Order;
    ArraySortedBy "Array" "sorted_by" "fn(fn(T, T) -> Bool) -> Array<T>"
        "A new array in the order of the function, which says whether its first item has to come before its second one.";
    ArrayJoin "Array" "join" "fn(String) -> String"
        "All the texts in a row, with this text between them." needs Text;

    MapLength "Map" "length" "fn() -> Int"
        "How many keys the map has.";
    MapIsEmpty "Map" "is_empty" "fn() -> Bool"
        "Whether the map has no keys.";
    MapGet "Map" "get" "fn(K) -> Option<V>"
        "The value of this key, or `None` if the map doesn't have the key.";
    MapContainsKey "Map" "contains_key" "fn(K) -> Bool"
        "Whether the map has this key.";
    MapRemove "Map" "remove" "fn(K)"
        "Takes the key and its value out. Does nothing if the map doesn't have the key." changes true;
    MapClear "Map" "clear" "fn()"
        "Takes all keys out." changes true;
    MapKeys "Map" "keys" "fn() -> Array<K>"
        "The keys, in the order in which they were added.";
    MapValues "Map" "values" "fn() -> Array<V>"
        "The values, in the order in which their keys were added.";
    MapEntries "Map" "entries" "fn() -> Array<MapEntry<K, V>>"
        "Each key with its value, in the order in which they were added. `for (key, value) in map.entries()` walks through them.";
    MapEach "Map" "each" "fn(fn(K, V))"
        "Calls the function with each key and its value, in the order in which they were added.";

    OptionIsSome "Option" "is_some" "fn() -> Bool"
        "Whether there is a value.";
    OptionIsNone "Option" "is_none" "fn() -> Bool"
        "Whether there is no value.";
    OptionUnwrapOr "Option" "unwrap_or" "fn(T) -> T"
        "The value, or this one if there is none.";
    OptionMap "Option" "map" "fn(fn(T) -> U) -> Option<U>"
        "The result of the function for the value, if there is one.";
    OptionAndThen "Option" "and_then" "fn(fn(T) -> Option<U>) -> Option<U>"
        "Like `map` for a function that returns an Option itself.";
    OptionOkOr "Option" "ok_or" "fn(F) -> Result<T, F>"
        "`Ok` with the value, or `Err` with this error if there is none.";
    OptionExpect "Option" "expect" "fn(String) -> T"
        "The value. Panics with this message if there is none.";

    ResultIsOk "Result" "is_ok" "fn() -> Bool"
        "Whether it is `Ok`.";
    ResultIsErr "Result" "is_err" "fn() -> Bool"
        "Whether it is `Err`.";
    ResultUnwrapOr "Result" "unwrap_or" "fn(T) -> T"
        "The value, or this one if it is an `Err`.";
    ResultMap "Result" "map" "fn(fn(T) -> U) -> Result<U, E>"
        "The result of the function for the value of an `Ok`. An `Err` stays as it is.";
    ResultMapErr "Result" "map_err" "fn(fn(E) -> F) -> Result<T, F>"
        "The result of the function for the error of an `Err`. An `Ok` stays as it is.";
    ResultAndThen "Result" "and_then" "fn(fn(T) -> Result<U, E>) -> Result<U, E>"
        "Like `map` for a function that returns a Result itself.";
    ResultOk "Result" "ok" "fn() -> Option<T>"
        "The value as an Option, without the error.";
    ResultExpect "Result" "expect" "fn(String) -> T"
        "The value. Panics with this message and the error if it is an `Err`.";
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

/// A function or a constant that every program has, for the docs.
#[derive(Debug)]
pub struct NameInfo {
    /// Its name in a program.
    pub name: &'static str,
    /// Its type, written the way Nawia writes it. `T` can be any type that
    /// fits.
    pub signature: &'static str,
    /// What it does, in a sentence or two.
    pub doc: &'static str,
}

/// The functions and constants of the library.
pub const NAMES: &[NameInfo] = &[
    NameInfo {
        name: "print",
        signature: "fn(T)",
        doc: "Writes a value and a newline. It works for every type that holds no function.",
    },
    NameInfo {
        name: "panic",
        signature: "fn(String) -> Never",
        doc: "Stops the program with this message.",
    },
    NameInfo {
        name: "min",
        signature: "fn(T, T) -> T",
        doc: "The smaller one of two Ints or two Floats. If one is NaN, so is the result.",
    },
    NameInfo {
        name: "max",
        signature: "fn(T, T) -> T",
        doc: "The bigger one of two Ints or two Floats. If one is NaN, so is the result.",
    },
    NameInfo {
        name: "pi",
        signature: "Float",
        doc: "The number π, 3.141592653589793.",
    },
];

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
        Type::Map(..) => "Map",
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
    pub(crate) fn types(&self, ty: &Type, fresh: impl FnMut() -> Type) -> (Vec<Type>, Type) {
        let mut letters = HashMap::new();
        let names = match ty {
            Type::Map(..) => ["K", "V"],
            _ => ["T", "E"],
        };
        for (name, part) in names.into_iter().zip(ty.parts()) {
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
pub(crate) fn written_type(code: &str) -> ast::Type {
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
            "Map" => Type::Map(part(0), part(1)),
            "MapEntry" => Type::MapEntry(part(0), part(1)),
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
                "Map" => Type::Map(inside, Box::new(Type::Unit)),
                _ => Type::Int,
            };
            info.types(&receiver, || Type::Never);
        }
    }

    /// `docs/LIBRARY.md` is written from the table. If it differs, run the
    /// tests again with `UPDATE_DOCS=1`, and read what changed.
    #[test]
    fn the_library_page_is_up_to_date() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/LIBRARY.md");
        let wanted = library_page();
        if std::env::var_os("UPDATE_DOCS").is_some() {
            std::fs::write(path, &wanted).expect("the page can be written");
        }
        let found = std::fs::read_to_string(path).unwrap_or_default();
        // Git on Windows may give the file other line ends.
        assert!(
            found.replace("\r\n", "\n") == wanted,
            "docs/LIBRARY.md is out of date"
        );
    }

    /// Every name of the table is one that the checker knows.
    #[test]
    fn the_names_are_the_functions() {
        let functions: Vec<&str> = NAMES.iter().map(|info| info.name).collect();
        let known: Vec<&str> = BuiltIn::NAMES.iter().copied().chain(["pi"]).collect();
        assert_eq!(functions, known);
    }

    fn library_page() -> String {
        let mut page = String::from(
            "# The Nawia standard library\n\n\
             Every program has these functions and methods. The rules are in \
             [the specification](SPEC.md), section 8.\n\n\
             This page is written by a test from the table that the compiler uses, \
             so it is always right. Don't change it by hand.\n\n\
             In the types, `T` and `E` are the types inside the value before the dot: \
             the items of an `Array<T>`, the value of an `Option<T>`, the value and the \
             error of a `Result<T, E>`. `K` and `V` are the keys and the values of a \
             `Map<K, V>`. `U` and `F` can be any type. A star marks the methods that \
             change the array or the map in place, so they need a `var`.\n\n\
             ## Functions and constants\n\n| Name | Type | What it does |\n|---|---|---|\n",
        );
        for info in NAMES {
            page += &format!(
                "| `{}` | `{}` | {} |\n",
                info.name, info.signature, info.doc
            );
        }
        let mut receiver = "?";
        for info in METHODS {
            if info.receiver != receiver {
                receiver = info.receiver;
                page += &match receiver {
                    "" => "\n## Every type\n".to_string(),
                    "Int" | "Float" | "String" => format!("\n## {receiver}\n"),
                    "Array" | "Option" => format!("\n## {receiver}<T>\n"),
                    "Map" => "\n## Map<K, V>\n".to_string(),
                    _ => format!("\n## {receiver}<T, E>\n"),
                };
                page += "\n| Method | Type | What it does |\n|---|---|---|\n";
            }
            let star = if info.changes { "*" } else { "" };
            let (name, signature, doc) = (info.name, info.signature, info.doc);
            page += &format!("| `{name}`{star} | `{signature}` | {doc} |\n");
        }
        page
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
