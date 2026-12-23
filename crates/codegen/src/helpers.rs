//! Functions that the compiler writes itself and adds to a program, such as
//! the one that joins two Strings. Only those that a program needs are made.

use nawia_types::Type;
use wasm_encoder::ValType;

use crate::Context;
use crate::array_methods::ArrayMethod;
use crate::closures::Callee;
use crate::function::Builder;
use crate::maps::MapMethod;

/// A function that the compiler writes itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Helper {
    // Strings, in `strings.rs`.
    NewText,
    FromMemory,
    ToMemory,
    Concat,
    StringEqual,
    StringCompare,
    Reserve,
    Append,
    PushByte,
    AppendMemory,
    Finish,
    WriteInt,
    WriteFloat,
    WriteQuoted,
    PrintString,
    // The methods of String, in `string_methods.rs`.
    StringLength,
    Offset,
    StringSlice,
    MatchesAt,
    Find,
    Contains,
    EndsWith,
    Chars,
    ParseInt,
    ParseFloat,
    CodePoint,
    Room,
    Piece,
    Trim,
    Upper,
    Lower,
    IndexOf,
    Repeat,
    Split,
    Lines,
    Replace,
    // The methods of numbers, in `number_methods.rs`.
    Round,
    ToInt,
    ToFixed,
    // Values as text, in `text.rs`.
    Write(Type),
    Text(Type),
    // Arrays, in `arrays.rs`. The type is that of the array.
    Position,
    Item(Type),
    Push(Type),
    Pop(Type),
    Insert(Type),
    Remove(Type),
    /// A method that only looks at its array, in `array_methods.rs`.
    ArrayMethod(ArrayMethod),
    // Maps, in `maps.rs`. The type is that of the map.
    HashString,
    MapSlotOf(Type),
    MapFind(Type),
    MapAdd(Type),
    MapAt(Type),
    MapValueAt(Type),
    MapSlot(Type),
    MapRebuild(Type),
    MapRemove(Type),
    /// A method that only looks at its map.
    MapMethod(MapMethod),
    /// An array, a map or a struct that nobody else holds.
    Unique(Type),
    /// `==` on two values with parts, in `equality.rs`.
    Equal(Type),
    /// Functions as values, in `closures.rs`: something with a name as a
    /// function value of this type.
    Wrapper(Callee, Type),
}

/// What is known of a helper before its code is there.
pub(crate) struct Shape {
    /// For the messages of engines.
    pub name: String,
    pub params: Vec<ValType>,
    pub result: Option<ValType>,
    /// The type of the function, if it has to be one that is already there.
    /// Code that calls a function value wants exactly the type of that value,
    /// and not another one with the same parameters.
    pub ty: Option<u32>,
}

impl Shape {
    pub fn new(name: impl Into<String>, params: Vec<ValType>, result: Option<ValType>) -> Self {
        Shape {
            name: name.into(),
            params,
            result,
            ty: None,
        }
    }
}

impl Context<'_> {
    /// The number of a helper. The first time that one is asked for, it is
    /// made. It gets its number before its code, because a helper for a type
    /// that contains itself calls itself.
    pub fn helper(&mut self, helper: Helper) -> u32 {
        if let Some(&function) = self.helpers.get(&helper) {
            return function;
        }
        let shape = Builder::empty(self, 0).shape(&helper);
        let params = shape.params.len() as u32;
        let ty = match shape.ty {
            Some(ty) => ty,
            None => self.layout.signature((shape.params, shape.result)),
        };
        let function = self.module.declare(&shape.name, ty);
        self.helpers.insert(helper.clone(), function);
        let mut builder = Builder::empty(self, params);
        builder.body(&helper);
        let code = builder.finish();
        self.module.define(function, code);
        function
    }
}

impl Builder<'_, '_> {
    fn shape(&mut self, helper: &Helper) -> Shape {
        match helper {
            Helper::Write(_) | Helper::Text(_) => self.text_shape(helper),
            Helper::Position
            | Helper::Item(_)
            | Helper::Push(_)
            | Helper::Pop(_)
            | Helper::Insert(_)
            | Helper::Remove(_) => self.array_shape(helper),
            Helper::ArrayMethod(call) => self.array_method_shape(call),
            Helper::HashString
            | Helper::MapSlotOf(_)
            | Helper::MapFind(_)
            | Helper::MapAdd(_)
            | Helper::MapAt(_)
            | Helper::MapValueAt(_)
            | Helper::MapSlot(_)
            | Helper::MapRebuild(_)
            | Helper::MapRemove(_)
            | Helper::MapMethod(_) => self.map_shape(helper),
            Helper::Unique(ty) => self.unique_shape(ty),
            Helper::Equal(ty) => self.equal_shape(ty),
            Helper::Wrapper(callee, ty) => self.wrapper_shape(*callee, ty),
            Helper::Round | Helper::ToInt | Helper::ToFixed => self.number_shape(helper),
            _ => self.string_shape(helper),
        }
    }

    /// The code of a helper. Its parameters are the first variables.
    fn body(&mut self, helper: &Helper) {
        match helper {
            Helper::Write(_) | Helper::Text(_) => self.text_body(helper),
            Helper::Position
            | Helper::Item(_)
            | Helper::Push(_)
            | Helper::Pop(_)
            | Helper::Insert(_)
            | Helper::Remove(_) => self.array_body(helper),
            Helper::ArrayMethod(call) => self.array_method_body(call),
            Helper::HashString
            | Helper::MapSlotOf(_)
            | Helper::MapFind(_)
            | Helper::MapAdd(_)
            | Helper::MapAt(_)
            | Helper::MapValueAt(_)
            | Helper::MapSlot(_)
            | Helper::MapRebuild(_)
            | Helper::MapRemove(_)
            | Helper::MapMethod(_) => self.map_body(helper),
            Helper::Unique(ty) => self.unique_body(ty),
            Helper::Equal(ty) => self.equal_body(ty),
            Helper::Wrapper(callee, ty) => self.wrapper_body(*callee, ty),
            Helper::Round | Helper::ToInt | Helper::ToFixed => self.number_body(helper),
            _ => self.string_body(helper),
        }
    }
}
