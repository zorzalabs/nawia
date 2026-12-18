//! `match` and its patterns.

use nawia_types::Type;
use nawia_types::tree::{Arm, Expr, Pattern};
use wasm_encoder::{BlockType, HeapType, Instruction as I};

use crate::function::{Builder, Flow, Use, field_get};
use crate::helpers::Helper;
use crate::layout::TAG;

impl Builder<'_, '_> {
    /// Each arm is a frame. A pattern that doesn't fit jumps to the end of its
    /// frame, where the next arm starts. An arm that fits leaves its value and
    /// jumps to the end of the whole `match`.
    pub fn match_expr(&mut self, subject: &Expr, arms: &[Arm], ty: &Type, how: Use) -> Flow {
        // A guard can run any code. If it changes the variable that is looked
        // at, the arms after it still have to see the old value.
        let has_guard = arms.iter().any(|arm| arm.guard.is_some());
        self.eval(subject, if has_guard { Use::Keep } else { Use::Peek })?;
        let held = self.value_type(&subject.ty).map(|ty| (ty, self.temp(ty)));
        if let Some((_, temp)) = held {
            self.add(I::LocalSet(temp));
        }
        let value = held.map(|(_, temp)| temp);
        let result = self.block_type(ty);
        let done = self.open(I::Block(result));
        for arm in arms {
            let next = self.open(I::Block(BlockType::Empty));
            self.pattern(&arm.pattern, value, &subject.ty, next);
            let _ = self.arm(arm, next, done, how);
            self.close();
        }
        // The checker makes sure that one of the arms fits.
        self.add(I::Unreachable);
        self.close();
        if let Some((ty, temp)) = held {
            self.free(ty, temp);
        }
        Flow::Continue(())
    }

    /// The guard and the body of an arm whose pattern fits.
    fn arm(&mut self, arm: &Arm, next: u32, done: u32, how: Use) -> Flow {
        if let Some(guard) = &arm.guard {
            self.expr(guard)?;
            self.add(I::I32Eqz);
            self.add(I::BrIf(self.distance(next)));
        }
        self.eval(&arm.body, how)?;
        self.add(I::Br(self.distance(done)));
        Flow::Continue(())
    }

    /// Jumps to the end of the frame `fail` if the value in the variable
    /// `value` doesn't look like the pattern says. The names in the pattern
    /// get their values on the way. If it doesn't fit in the end, that doesn't
    /// matter, because no other code uses these names.
    ///
    /// A value of the type `()` has no variable.
    fn pattern(&mut self, pattern: &Pattern, value: Option<u32>, ty: &Type, fail: u32) {
        let get = value.map_or(I::Nop, I::LocalGet);
        match pattern {
            Pattern::Any => {}
            Pattern::Name(local) => {
                if value.is_some() {
                    self.add(get);
                    // Now the name holds it too.
                    self.mark(ty);
                }
                self.declare(*local);
            }
            Pattern::Int(wanted) => {
                self.add_all([get, I::I64Const(*wanted), I::I64Ne]);
                self.add(I::BrIf(self.distance(fail)));
            }
            Pattern::Range(first, last) => {
                self.add_all([get.clone(), I::I64Const(*first), I::I64LtS]);
                self.add_all([get, I::I64Const(*last), I::I64GtS, I::I32Or]);
                self.add(I::BrIf(self.distance(fail)));
            }
            Pattern::String(wanted) => {
                self.add(get);
                self.string(wanted);
                self.help(Helper::StringEqual);
                self.add(I::I32Eqz);
                self.add(I::BrIf(self.distance(fail)));
            }
            Pattern::Bool(wanted) => {
                self.add(get);
                if *wanted {
                    self.add(I::I32Eqz);
                }
                self.add(I::BrIf(self.distance(fail)));
            }
            Pattern::Variant(index, patterns) => {
                let info = self.context.layout.variants(ty);
                self.add_all([get.clone(), field_get(info.base, TAG)]);
                self.add_all([I::I32Const(*index as i32), I::I32Ne]);
                self.add(I::BrIf(self.distance(fail)));
                let variant = &info.variants[*index];
                for (number, pattern) in patterns.iter().enumerate() {
                    if matches!(pattern, Pattern::Any) {
                        continue;
                    }
                    let inside = variant.fields[number].map(|(field, ty)| {
                        let temp = self.temp(ty);
                        self.add(get.clone());
                        self.add(I::RefCastNonNull(HeapType::Concrete(variant.ty)));
                        self.add_all([field_get(variant.ty, field), I::LocalSet(temp)]);
                        (ty, temp)
                    });
                    let temp = inside.map(|(_, temp)| temp);
                    self.pattern(pattern, temp, &variant.types[number], fail);
                    if let Some((ty, temp)) = inside {
                        self.free(ty, temp);
                    }
                }
            }
            Pattern::Struct(patterns) => {
                let Type::Struct(id) = ty else {
                    unreachable!("the checker allows this pattern only for structs");
                };
                let info = self.context.layout.structure(*id);
                let types = &self.context.program.structs[id.0].fields;
                for (index, pattern) in patterns {
                    if matches!(pattern, Pattern::Any) {
                        continue;
                    }
                    let inside = info.fields[*index].map(|(field, ty)| {
                        let temp = self.temp(ty);
                        self.add_all([get.clone(), field_get(info.ty, field)]);
                        self.add(I::LocalSet(temp));
                        (ty, temp)
                    });
                    let temp = inside.map(|(_, temp)| temp);
                    self.pattern(pattern, temp, &types[*index].ty, fail);
                    if let Some((ty, temp)) = inside {
                        self.free(ty, temp);
                    }
                }
            }
            Pattern::Or(patterns) => {
                let fits = self.open(I::Block(BlockType::Empty));
                for pattern in patterns {
                    let next = self.open(I::Block(BlockType::Empty));
                    self.pattern(pattern, value, ty, next);
                    self.add(I::Br(self.distance(fits)));
                    self.close();
                }
                self.add(I::Br(self.distance(fail)));
                self.close();
            }
        }
    }
}
