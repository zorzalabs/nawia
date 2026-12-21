//! The methods of arrays that only look at the array: `get`, `map`, `filter`
//! and the like. Those that change it, such as `push`, are in `arrays.rs`.
//!
//! Each method is a function for each type of array that the program calls it
//! on. An item that goes somewhere else, into a function or into a new array,
//! is in two places from then on, so it gets the flag for copy on write. An
//! item that goes into an `Option` needs nothing: whoever takes a value out of
//! an enum gives it the flag.

use nawia_interp::panics;
use nawia_types::tree::Expr;
use nawia_types::{Method, Type};
use wasm_encoder::{BlockType, Instruction as I, ValType};

use crate::function::{Builder, Flow, Use, field_get, field_set};
use crate::helpers::{Helper, Shape};
use crate::layout::{ArrayInfo, ITEMS, LENGTH, Layout, SHARED, reference};
use crate::reach::During;

/// A method for arrays of one type. A program can call `map` with functions
/// of many types, and each one needs its own code.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ArrayMethod {
    pub method: Method,
    /// The type of the array.
    pub array: Type,
    /// The types of what is in the `( )`.
    pub args: Vec<Type>,
    pub result: Type,
}

impl Builder<'_, '_> {
    /// Calls a method that only looks at its array. `expr` is the whole call.
    pub fn array_method(
        &mut self,
        method: Method,
        receiver: &Expr,
        args: &[Expr],
        expr: &Expr,
    ) -> Flow {
        let function = args.iter().find(|arg| matches!(arg.ty, Type::Function(..)));
        // The method looks at the array after the arguments are worked out,
        // and it may walk over it while a function runs. If any of that can
        // change the variable which the array is in, the array gets the flag,
        // so that such a change makes a copy.
        let how = self.held(receiver, During::Call(args));
        self.eval(receiver, how)?;
        for arg in args {
            match method {
                // These only look at what they get. `concat` gives the flag
                // to the items that it takes over, and not to their array.
                Method::ArrayContains | Method::ArrayConcat | Method::ArrayJoin => {
                    self.eval(arg, Use::Peek)?;
                }
                _ => self.expr(arg)?,
            }
        }
        if method == Method::ArraySlice {
            let table = self.no_slice(expr.span, panics::items);
            self.add(I::I32Const(table));
        }
        if let Some(function) = function {
            self.set_site(&function.ty, expr.span);
        }
        self.help(Helper::ArrayMethod(ArrayMethod {
            method,
            array: receiver.ty.clone(),
            args: args.iter().map(|arg| arg.ty.clone()).collect(),
            result: expr.ty.clone(),
        }));
        Flow::Continue(())
    }

    pub fn array_method_shape(&mut self, call: &ArrayMethod) -> Shape {
        let info = self.context.layout.array(&call.array);
        let mut params = vec![reference(info.ty)];
        params.extend(call.args.iter().filter_map(|ty| self.value_type(ty)));
        if call.method == Method::ArraySlice {
            // The messages, if it doesn't fit.
            params.push(ValType::I32);
        }
        let name = self.context.type_name(&call.array);
        Shape::new(
            format!("{name}.{}", call.method.name()),
            params,
            self.value_type(&call.result),
        )
    }

    /// Puts the item at the position in the variable `index` on the stack.
    /// The array is the first parameter.
    fn item_at(&mut self, info: ArrayInfo, index: u32) {
        self.add_all([I::LocalGet(0), field_get(info.ty, ITEMS)]);
        self.add(I::LocalGet(index));
        self.item_get(info);
    }

    /// Gives the flag to all items of the object in the variable `items`, up
    /// to the number in the variable `count`. They are in another array too.
    fn mark_items(&mut self, info: ArrayInfo, item: &Type, items: u32, count: u32) {
        if !Layout::is_flagged(item) {
            return;
        }
        let inside = self.flagged_type(item);
        let index = self.local(ValType::I32);
        self.count_up(index, count, |code| {
            code.add_all([I::LocalGet(items), I::LocalGet(index)]);
            code.add_all([I::ArrayGet(info.backing), I::I32Const(1)]);
            code.add(field_set(inside, SHARED));
        });
    }

    /// The array is the first parameter, and what was in the `( )` follows.
    pub fn array_method_body(&mut self, call: &ArrayMethod) {
        let info = self.context.layout.array(&call.array);
        let item = Self::item_type(&call.array).clone();
        let int = ValType::I32;
        // Where each argument is. One of the type `()` has no place.
        let mut next = 1;
        let places: Vec<Option<u32>> = (call.args.iter())
            .map(|ty| {
                let place = self.value_type(ty).map(|_| next);
                next += u32::from(place.is_some());
                place
            })
            .collect();
        let get = |code: &mut Self, arg: usize| {
            if let Some(place) = places[arg] {
                code.add(I::LocalGet(place));
            }
        };
        let (length, index) = (self.local(int), self.local(int));
        self.add_all([I::LocalGet(0), field_get(info.ty, LENGTH)]);
        self.add(I::LocalSet(length));
        // Calls the function in the argument with this number. It gets what
        // `before` puts on the stack, and then the item of this round.
        let call_with = |code: &mut Self, arg: usize, before: &dyn Fn(&mut Self)| {
            let function = places[arg].expect("a function is an object");
            code.add(I::LocalGet(function));
            before(code);
            code.item_at(info, index);
            code.mark(&item);
            code.call_held(function, &call.args[arg]);
        };
        let nothing = |_: &mut Self| {};
        let leave_with = |code: &mut Self, value: i32| {
            code.open(I::If(BlockType::Empty));
            code.add_all([I::I32Const(value), I::Return]);
            code.close();
        };
        match call.method {
            Method::ArrayGet => {
                let result = self.block_type(&call.result);
                self.add_all([I::LocalGet(1), I::LocalGet(length), I::I64ExtendI32U]);
                // Without a sign, a negative index is a huge one.
                self.add(I::I64GeU);
                self.open(I::If(result));
                self.add(I::I32Const(1));
                self.new_variant(1, &call.result);
                self.add_all([I::Else, I::LocalGet(1), I::I32WrapI64, I::LocalSet(index)]);
                self.add(I::I32Const(0));
                self.item_at(info, index);
                self.new_variant(0, &call.result);
                self.close();
            }
            Method::ArrayFirst | Method::ArrayLast => {
                let result = self.block_type(&call.result);
                self.add_all([I::LocalGet(length), I::I32Eqz]);
                self.open(I::If(result));
                self.add(I::I32Const(1));
                self.new_variant(1, &call.result);
                self.add(I::Else);
                if call.method == Method::ArrayLast {
                    self.add_all([I::LocalGet(length), I::I32Const(1), I::I32Sub]);
                    self.add(I::LocalSet(index));
                }
                self.add(I::I32Const(0));
                self.item_at(info, index);
                self.new_variant(0, &call.result);
                self.close();
            }
            Method::ArrayEach => {
                self.count_up(index, length, |code| call_with(code, 0, &nothing));
            }
            Method::ArrayMap => {
                let out = self.context.layout.array(&call.result);
                let items = self.local(reference(out.backing));
                self.add_all([I::LocalGet(length), I::ArrayNewDefault(out.backing)]);
                self.add(I::LocalSet(items));
                self.count_up(index, length, |code| {
                    code.add_all([I::LocalGet(items), I::LocalGet(index)]);
                    call_with(code, 0, &nothing);
                    code.item_set(out);
                });
                self.add_all([I::I32Const(0), I::LocalGet(length), I::LocalGet(items)]);
                self.add(I::StructNew(out.ty));
            }
            Method::ArrayFilter => {
                let items = self.local(reference(info.backing));
                let kept = self.local(int);
                // Room for all of them, so nothing has to grow on the way.
                self.add_all([I::LocalGet(length), I::ArrayNewDefault(info.backing)]);
                self.add(I::LocalSet(items));
                self.count_up(index, length, |code| {
                    call_with(code, 0, &nothing);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::LocalGet(items), I::LocalGet(kept)]);
                    code.item_at(info, index);
                    code.item_set(info);
                    code.add_all([I::LocalGet(kept), I::I32Const(1), I::I32Add]);
                    code.add(I::LocalSet(kept));
                    code.close();
                });
                self.add_all([I::I32Const(0), I::LocalGet(kept), I::LocalGet(items)]);
                self.add(I::StructNew(info.ty));
            }
            Method::ArrayFold => {
                // The first argument is the value so far, and each round
                // gives the next one.
                self.count_up(index, length, |code| {
                    call_with(code, 1, &|code| get(code, 0));
                    if let Some(so_far) = places[0] {
                        code.add(I::LocalSet(so_far));
                    }
                });
                get(self, 0);
            }
            Method::ArrayAny | Method::ArrayAll => {
                let is_any = call.method == Method::ArrayAny;
                self.count_up(index, length, |code| {
                    call_with(code, 0, &nothing);
                    if !is_any {
                        code.add(I::I32Eqz);
                    }
                    leave_with(code, is_any.into());
                });
                self.add(I::I32Const((!is_any).into()));
            }
            Method::ArrayFind => {
                self.count_up(index, length, |code| {
                    call_with(code, 0, &nothing);
                    code.open(I::If(BlockType::Empty));
                    code.add(I::I32Const(0));
                    code.item_at(info, index);
                    code.new_variant(0, &call.result);
                    code.add(I::Return);
                    code.close();
                });
                self.add(I::I32Const(1));
                self.new_variant(1, &call.result);
            }
            Method::ArrayContains => {
                self.count_up(index, length, |code| {
                    code.item_at(info, index);
                    get(code, 0);
                    code.equal(&item);
                    leave_with(code, 1);
                });
                self.add(I::I32Const(0));
            }
            // (array, from, to, messages)
            Method::ArraySlice => {
                let items = self.local(reference(info.backing));
                let size = self.local(int);
                self.slice_check(length);
                self.add_all([I::LocalGet(2), I::LocalGet(1), I::I64Sub, I::I32WrapI64]);
                self.add_all([I::LocalTee(size), I::ArrayNewDefault(info.backing)]);
                self.add_all([I::LocalTee(items), I::I32Const(0)]);
                self.add_all([I::LocalGet(0), field_get(info.ty, ITEMS)]);
                self.add_all([I::LocalGet(1), I::I32WrapI64, I::LocalGet(size)]);
                self.add(copy(info));
                self.mark_items(info, &item, items, size);
                self.add_all([I::I32Const(0), I::LocalGet(size), I::LocalGet(items)]);
                self.add(I::StructNew(info.ty));
            }
            Method::ArrayConcat => {
                let items = self.local(reference(info.backing));
                let (second, size) = (self.local(int), self.local(int));
                self.add_all([I::LocalGet(1), field_get(info.ty, LENGTH)]);
                self.add_all([I::LocalTee(second), I::LocalGet(length), I::I32Add]);
                self.add_all([I::LocalTee(size), I::ArrayNewDefault(info.backing)]);
                self.add_all([I::LocalTee(items), I::I32Const(0)]);
                self.add_all([I::LocalGet(0), field_get(info.ty, ITEMS)]);
                self.add_all([I::I32Const(0), I::LocalGet(length), copy(info)]);
                self.add_all([I::LocalGet(items), I::LocalGet(length)]);
                self.add_all([I::LocalGet(1), field_get(info.ty, ITEMS)]);
                self.add_all([I::I32Const(0), I::LocalGet(second), copy(info)]);
                self.mark_items(info, &item, items, size);
                self.add_all([I::I32Const(0), I::LocalGet(size), I::LocalGet(items)]);
                self.add(I::StructNew(info.ty));
            }
            // (array, text between the items)
            Method::ArrayJoin => {
                let text = self.local(reference(self.context.layout.text));
                self.new_text();
                self.add(I::LocalSet(text));
                self.count_up(index, length, |code| {
                    code.add(I::LocalGet(index));
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::LocalGet(text), I::LocalGet(1)]);
                    code.help(Helper::Append);
                    code.close();
                    code.add(I::LocalGet(text));
                    code.item_at(info, index);
                    code.help(Helper::Append);
                });
                self.add(I::LocalGet(text));
                self.help(Helper::Finish);
            }
            method => unreachable!("`{}` is no method of arrays that is there", method.name()),
        }
    }
}

/// Copies items from one object to another one.
fn copy(info: ArrayInfo) -> I<'static> {
    I::ArrayCopy {
        array_type_index_dst: info.backing,
        array_type_index_src: info.backing,
    }
}
