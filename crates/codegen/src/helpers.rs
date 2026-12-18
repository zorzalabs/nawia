//! Functions that the compiler writes itself and adds to a program, such as
//! the one that joins two Strings. Only those that a program needs are made.

use nawia_types::Type;
use wasm_encoder::ValType;

use crate::Context;
use crate::function::Builder;

/// A function that the compiler writes itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Helper {
    // Strings, in `strings.rs`.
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
    /// An array or a struct that nobody else holds.
    Unique(Type),
}

/// What is known of a helper before its code is there.
pub(crate) struct Shape {
    /// For the messages of engines.
    pub name: String,
    pub params: Vec<ValType>,
    pub result: Option<ValType>,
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
        let ty = self.layout.signature((shape.params, shape.result));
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
            Helper::Unique(ty) => self.unique_shape(ty),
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
            Helper::Unique(ty) => self.unique_body(ty),
            _ => self.string_body(helper),
        }
    }
}
