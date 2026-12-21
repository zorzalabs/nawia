//! `==` on values with parts: arrays, structs, and the variants of enums, of
//! `Option` and of `Result`. Two of them are equal if all their parts are.
//!
//! Each type gets a function that compares two values of it. For the parts it
//! calls the functions of their types, so values that are nested very deeply
//! need as much of the call stack as they are deep.

use nawia_types::Type;
use nawia_types::tree::BinaryOp;
use wasm_encoder::{BlockType, HeapType, Instruction as I, ValType};

use crate::function::{Builder, field_get};
use crate::helpers::{Helper, Shape};
use crate::layout::{ITEMS, LENGTH, TAG};

impl Builder<'_, '_> {
    /// `==` or `!=` on the two values of the type `ty` on the stack.
    pub fn equality(&mut self, op: BinaryOp, ty: &Type) {
        self.equal(ty);
        if op == BinaryOp::NotEqual {
            self.add(I::I32Eqz);
        }
    }

    /// Says whether the two values of the type `ty` on the stack are equal.
    /// Values of the type `()` take no place there, and are always equal.
    pub fn equal(&mut self, ty: &Type) {
        match ty {
            Type::Int => self.add(I::I64Eq),
            // `NaN` is not equal to itself, also inside of other values.
            Type::Float => self.add(I::F64Eq),
            Type::Bool => self.add(I::I32Eq),
            Type::String => self.help(Helper::StringEqual),
            Type::Unit | Type::Never | Type::Unknown(_) | Type::Error => self.add(I::I32Const(1)),
            // The checker doesn't let a program compare functions.
            Type::Function(..) => self.add_all([I::Drop, I::Drop, I::I32Const(0)]),
            _ => self.help(Helper::Equal(ty.clone())),
        }
    }

    pub fn equal_shape(&mut self, ty: &Type) -> Shape {
        let value = self.value_type(ty).expect("values with parts are objects");
        let name = self.context.type_name(ty);
        Shape::new(
            format!("{name} == {name}"),
            vec![value, value],
            Some(ValType::I32),
        )
    }

    /// The two values are the parameters.
    pub fn equal_body(&mut self, ty: &Type) {
        let differ = |code: &mut Self| {
            code.open(I::If(BlockType::Empty));
            code.add_all([I::I32Const(0), I::Return]);
            code.close();
        };
        match ty {
            Type::Array(item) => {
                let info = self.context.layout.array(ty);
                let (length, index) = (self.local(ValType::I32), self.local(ValType::I32));
                self.add_all([I::LocalGet(0), field_get(info.ty, LENGTH)]);
                self.add(I::LocalTee(length));
                self.add_all([I::LocalGet(1), field_get(info.ty, LENGTH), I::I32Ne]);
                differ(self);
                if info.item.is_some() {
                    self.count_up(index, length, |code| {
                        for array in [0, 1] {
                            code.add_all([I::LocalGet(array), field_get(info.ty, ITEMS)]);
                            code.add(I::LocalGet(index));
                            code.item_get(info);
                        }
                        code.equal(item);
                        code.add(I::I32Eqz);
                        differ(code);
                    });
                }
            }
            Type::Struct(id) => {
                let info = self.context.layout.structure(*id);
                let fields = &self.context.program.structs[id.0].fields;
                for (number, field) in fields.iter().enumerate() {
                    let Some((place, _)) = info.fields[number] else {
                        continue;
                    };
                    self.add_all([I::LocalGet(0), field_get(info.ty, place)]);
                    self.add_all([I::LocalGet(1), field_get(info.ty, place)]);
                    self.equal(&field.ty);
                    self.add(I::I32Eqz);
                    differ(self);
                }
            }
            Type::Enum(_) | Type::Option(_) | Type::Result(..) => {
                let info = self.context.layout.variants(ty);
                self.add_all([I::LocalGet(0), field_get(info.base, TAG)]);
                self.add_all([I::LocalGet(1), field_get(info.base, TAG), I::I32Ne]);
                differ(self);
                for (number, variant) in info.variants.iter().enumerate() {
                    if variant.fields.iter().all(Option::is_none) {
                        continue;
                    }
                    self.add_all([I::LocalGet(0), field_get(info.base, TAG)]);
                    self.add_all([I::I32Const(number as i32), I::I32Eq]);
                    self.open(I::If(BlockType::Empty));
                    for (value, ty) in variant.types.iter().enumerate() {
                        let Some((field, _)) = variant.fields[value] else {
                            continue;
                        };
                        for side in [0, 1] {
                            self.add(I::LocalGet(side));
                            self.add(I::RefCastNonNull(HeapType::Concrete(variant.ty)));
                            self.add(field_get(variant.ty, field));
                        }
                        self.equal(ty);
                        self.add(I::I32Eqz);
                        differ(self);
                    }
                    self.add_all([I::I32Const(1), I::Return]);
                    self.close();
                }
            }
            Type::Map(..) => self.equal_maps(ty),
            Type::MapEntry(..) => self.equal_entries(ty),
            _ => unreachable!("{ty:?} has no parts"),
        }
        self.add(I::I32Const(1));
    }
}
