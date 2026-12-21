//! Structs and the variants of enums, of `Option` and of `Result`.

use nawia_types::Type;
use nawia_types::tree::Expr;
use wasm_encoder::{HeapType, Instruction as I};

use crate::function::{Builder, Flow, Use, field_get};
use crate::layout::VariantInfo;

impl Builder<'_, '_> {
    /// A struct literal: the number of each field with its value, in the order
    /// in which they are written.
    pub fn struct_literal(&mut self, fields: &[(usize, Expr)], ty: &Type) -> Flow {
        let Type::Struct(id) = ty else {
            unreachable!("the type of a struct literal is a struct");
        };
        let info = self.context.layout.structure(*id);
        // The flag: nobody else holds the new struct.
        let flag = I::I32Const(0);
        if fields.iter().map(|(index, _)| index).is_sorted() {
            self.add(flag);
            for (_, value) in fields {
                self.expr(value)?;
            }
        } else {
            // The values are worked out as they are written, and then put in
            // the order of the declaration.
            let mut held = vec![None; fields.len()];
            for (index, value) in fields {
                self.expr(value)?;
                if let Some((_, ty)) = info.fields[*index] {
                    let temp = self.temp(ty);
                    self.add(I::LocalSet(temp));
                    held[*index] = Some((ty, temp));
                }
            }
            self.add(flag);
            for (ty, temp) in held.into_iter().flatten() {
                self.add(I::LocalGet(temp));
                self.free(ty, temp);
            }
        }
        self.add(I::StructNew(info.ty));
        Flow::Continue(())
    }

    /// A variant with its values.
    pub fn variant(&mut self, index: usize, values: &[Expr], ty: &Type) -> Flow {
        self.add(I::I32Const(index as i32));
        for value in values {
            self.expr(value)?;
        }
        self.new_variant(index, ty);
        Flow::Continue(())
    }

    /// Makes a variant out of its tag and its values, which are on the stack.
    pub fn new_variant(&mut self, index: usize, ty: &Type) {
        let info = self.context.layout.variants(ty);
        self.add(I::StructNew(info.variants[index].ty));
    }

    /// `base.field`
    pub fn field(&mut self, base: &Expr, index: usize, ty: &Type, how: Use) -> Flow {
        self.eval(base, Use::Peek)?;
        let place = match base.ty {
            Type::Struct(id) => {
                let info = self.context.layout.structure(id);
                info.fields[index].map(|(field, _)| (info.ty, field))
            }
            Type::MapEntry(..) => {
                let info = self.context.layout.entry(&base.ty);
                info.fields[index].map(|(field, _)| (info.ty, field))
            }
            _ => unreachable!("only structs and map entries have fields"),
        };
        match place {
            Some((ty, field)) => self.add(field_get(ty, field)),
            // A field of the type `()`.
            None => self.add(I::Drop),
        }
        if how != Use::Peek {
            self.mark(ty);
        }
        Flow::Continue(())
    }

    /// Takes a value out of the variant on the stack, which the code already
    /// knows to be this one. A value that comes out of an enum always gets the
    /// flag: enum values are passed around without one, so somebody else may
    /// hold the same one.
    pub fn payload(&mut self, variant: &VariantInfo, value: usize) {
        match variant.fields[value] {
            Some((field, _)) => {
                self.add(I::RefCastNonNull(HeapType::Concrete(variant.ty)));
                self.add(field_get(variant.ty, field));
                self.mark(&variant.types[value]);
            }
            None => self.add(I::Drop),
        }
    }
}
