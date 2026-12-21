//! Values as text: for `print`, for `"{value}"` and for `to_string`.

use nawia_types::{StructId, Type};
use wasm_encoder::{BlockType, HeapType, Instruction as I};

use crate::function::{Builder, field_get};
use crate::helpers::{Helper, Shape};
use crate::layout::{TAG, reference};

impl Builder<'_, '_> {
    /// For `Write`, which adds the text of a value to growing text, and for
    /// `Text`, which makes a String of it. Inside of another value, a String
    /// has quotes, and `Write` is for those places.
    pub fn text_shape(&mut self, helper: &Helper) -> Shape {
        let string = reference(self.context.layout.string);
        let text = reference(self.context.layout.text);
        match helper {
            Helper::Write(ty) => Shape::new(
                format!("add the text of {}", self.context.type_name(ty)),
                [text].into_iter().chain(self.value_type(ty)).collect(),
                None,
            ),
            Helper::Text(ty) => Shape::new(
                format!("text of {}", self.context.type_name(ty)),
                self.value_type(ty).into_iter().collect(),
                Some(string),
            ),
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
            Type::Unit | Type::Never | Type::Unknown(_) | Type::Error => self.write_known("()"),
            // The checker allows this only where nothing else would make
            // sense, as in the message of a failed `expect`.
            Type::Function(..) => self.write_known("<function>"),
            Type::Struct(id) => self.write_struct(*id),
            Type::Enum(_) | Type::Option(_) | Type::Result(..) => self.write_variants(ty),
            Type::Array(_) => self.write_array(ty),
            Type::Map(..) => self.write_map(ty),
            Type::MapEntry(..) => self.write_entry(ty),
        }
    }

    /// `Point { x: 1.0, y: 2.0 }`
    fn write_struct(&mut self, id: StructId) {
        let declared = &self.context.program.structs[id.0];
        if let Some(function) = declared.to_string {
            // The program has its own words for it. Its function holds on to
            // the struct from now on.
            self.add_all([I::LocalGet(0), I::LocalGet(1)]);
            self.mark(&Type::Struct(id));
            self.call(function);
            self.help(Helper::Append);
            return;
        }
        let info = self.context.layout.structure(id);
        for (number, field) in declared.fields.iter().enumerate() {
            let before = match number {
                0 => format!("{} {{ ", declared.name),
                _ => ", ".to_string(),
            };
            self.write_known(&format!("{before}{}: ", field.name));
            self.add(I::LocalGet(0));
            if let Some((field, _)) = info.fields[number] {
                self.add_all([I::LocalGet(1), field_get(info.ty, field)]);
            }
            self.help(Helper::Write(field.ty.clone()));
        }
        self.write_known(" }");
    }

    /// `Circle(Point { x: 0.0, y: 0.0 }, 2.0)`
    fn write_variants(&mut self, ty: &Type) {
        let program = self.context.program;
        if let Type::Enum(id) = ty
            && let Some(function) = program.enums[id.0].to_string
        {
            self.add_all([I::LocalGet(0), I::LocalGet(1)]);
            self.call(function);
            self.help(Helper::Append);
            return;
        }
        let info = self.context.layout.variants(ty);
        for (number, variant) in info.variants.iter().enumerate() {
            let name = self.context.variant_name(ty, number);
            self.add_all([I::LocalGet(1), field_get(info.base, TAG)]);
            self.add_all([I::I32Const(number as i32), I::I32Eq]);
            self.open(I::If(BlockType::Empty));
            for (value, ty) in variant.types.iter().enumerate() {
                let before = match value {
                    0 => format!("{name}("),
                    _ => ", ".to_string(),
                };
                self.write_known(&before);
                self.add(I::LocalGet(0));
                if let Some((field, _)) = variant.fields[value] {
                    self.add(I::LocalGet(1));
                    self.add(I::RefCastNonNull(HeapType::Concrete(variant.ty)));
                    self.add(field_get(variant.ty, field));
                }
                self.help(Helper::Write(ty.clone()));
            }
            self.write_known(match variant.types.is_empty() {
                true => &name,
                false => ")",
            });
            self.add(I::Return);
            self.close();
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
