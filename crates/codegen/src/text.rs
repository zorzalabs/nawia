//! Values as text: for `print`, for `"{value}"` and for `to_string`.

use nawia_types::Type;
use wasm_encoder::{BlockType, Instruction as I};

use crate::function::Builder;
use crate::helpers::{Helper, Shape};
use crate::layout::reference;

impl Builder<'_, '_> {
    /// For `Write`, which adds the text of a value to growing text, and for
    /// `Text`, which makes a String of it. Inside of another value, a String
    /// has quotes, and `Write` is for those places.
    pub fn text_shape(&mut self, helper: &Helper) -> Shape {
        let string = reference(self.context.layout.string);
        let text = reference(self.context.layout.text);
        match helper {
            Helper::Write(ty) => Shape {
                name: format!("add the text of {}", self.context.type_name(ty)),
                params: [text].into_iter().chain(self.value_type(ty)).collect(),
                result: None,
            },
            Helper::Text(ty) => Shape {
                name: format!("text of {}", self.context.type_name(ty)),
                params: self.value_type(ty).into_iter().collect(),
                result: Some(string),
            },
            _ => unreachable!("{helper:?} makes no text"),
        }
    }

    pub fn text_body(&mut self, helper: &Helper) {
        match helper {
            Helper::Text(ty) => self.text_of(ty),
            Helper::Write(ty) => self.write_body(ty),
            _ => unreachable!("{helper:?} makes no text"),
        }
    }

    fn text_of(&mut self, ty: &Type) {
        match ty {
            // The runtime writes the digits to the free memory.
            Type::Int | Type::Float => {
                let scratch = self.context.module.scratch;
                let runtime = &self.context.runtime;
                let digits = match ty {
                    Type::Int => runtime.int_text,
                    _ => runtime.float_text,
                };
                self.add_all([I::GlobalGet(scratch), I::LocalGet(0)]);
                self.add_all([I::GlobalGet(scratch), I::Call(digits)]);
                self.help(Helper::FromMemory);
            }
            Type::Bool => {
                let string = reference(self.context.layout.string);
                self.add(I::LocalGet(0));
                self.open(I::If(BlockType::Result(string)));
                self.string("true");
                self.add(I::Else);
                self.string("false");
                self.close();
            }
            Type::Unit => self.string("()"),
            _ => {
                let text = self.local(reference(self.context.layout.text));
                self.new_text();
                self.add_all([I::LocalTee(text), I::LocalGet(0)]);
                self.help(Helper::Write(ty.clone()));
                self.add(I::LocalGet(text));
                self.help(Helper::Finish);
            }
        }
    }

    /// The parameters are the growing text and, if it has one, the value.
    fn write_body(&mut self, ty: &Type) {
        match ty {
            Type::Int => {
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::WriteInt);
            }
            Type::Float => {
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::WriteFloat);
            }
            Type::String => {
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::WriteQuoted);
            }
            Type::Bool => {
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::Text(Type::Bool));
                self.help(Helper::Append);
            }
            Type::Unit | Type::Never => self.write_known("()"),
            _ => self.add(I::Unreachable),
        }
    }

    /// Adds a text that is known now to the growing text in the first
    /// parameter.
    pub fn write_known(&mut self, text: &str) {
        self.add(I::LocalGet(0));
        self.string(text);
        self.help(Helper::Append);
    }
}
