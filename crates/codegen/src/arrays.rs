//! Arrays. An array is an object with the flag for copy on write, its length,
//! and a second object that holds the items and can have room for more.

use nawia_diagnostics::Span;
use nawia_interp::panics::{self, Length};
use nawia_types::tree::{Block, Expr};
use nawia_types::{LocalId, Type};
use wasm_encoder::{BlockType, Instruction as I, ValType};

use crate::function::{Builder, Flow, Use, field_get, field_set};
use crate::helpers::{Helper, Shape};
use crate::layout::{ArrayInfo, ITEMS, LENGTH, SHARED, reference};
use crate::reach::During;

/// Longer array literals are filled item by item. Engines limit how many
/// values one instruction can take from the stack.
const MAX_AT_ONCE: usize = 1000;

/// The smallest room that a growing array gets.
const MIN_ROOM: i32 = 4;

impl Builder<'_, '_> {
    /// The type of the items of an array type.
    pub fn item_type(ty: &Type) -> &Type {
        match ty {
            Type::Array(item) => item,
            _ => unreachable!("{ty:?} is no array"),
        }
    }

    /// Reads an item. The object with the items and the position are on the
    /// stack. An item of the type `()` leaves nothing.
    pub fn item_get(&mut self, info: ArrayInfo) {
        match info.item {
            Some(_) => self.add(I::ArrayGet(info.backing)),
            None => self.add_all([I::Drop, I::Drop]),
        }
    }

    /// Writes an item. The object with the items, the position and the item
    /// are on the stack.
    pub fn item_set(&mut self, info: ArrayInfo) {
        if info.item.is_none() {
            // Something has to be there.
            self.add(I::I32Const(0));
        }
        self.add(I::ArraySet(info.backing));
    }

    /// Forgets the item at a position behind the end, so that the engine can
    /// free it. The object with the items and the position are on the stack.
    pub fn item_clear(&mut self, info: ArrayInfo) {
        match info.item {
            Some(ValType::Ref(ty)) => {
                self.add_all([I::RefNull(ty.heap_type), I::ArraySet(info.backing)]);
            }
            _ => self.add_all([I::Drop, I::Drop]),
        }
    }

    /// Makes an array out of the object with its items, which is on the stack
    /// below the length.
    fn new_array(&mut self, info: ArrayInfo, length: I<'static>) {
        let (items_ty, items) = (reference(info.backing), self.temp(reference(info.backing)));
        self.add(I::LocalSet(items));
        self.add_all([I::I32Const(0), length, I::LocalGet(items)]);
        self.add(I::StructNew(info.ty));
        self.free(items_ty, items);
    }

    /// `[a, b, c]`
    pub fn array_literal(&mut self, items: &[Expr], ty: &Type) -> Flow {
        let info = self.context.layout.array(ty);
        let length = items.len() as i32;
        if info.item.is_none() {
            for item in items {
                self.expr(item)?;
            }
            self.add_all([I::I32Const(length), I::ArrayNewDefault(info.backing)]);
        } else if items.len() <= MAX_AT_ONCE {
            for item in items {
                self.expr(item)?;
            }
            self.add(I::ArrayNewFixed {
                array_type_index: info.backing,
                array_size: items.len() as u32,
            });
        } else {
            let ty = reference(info.backing);
            let held = self.temp(ty);
            self.add_all([I::I32Const(length), I::ArrayNewDefault(info.backing)]);
            self.add(I::LocalSet(held));
            for (number, item) in items.iter().enumerate() {
                self.add_all([I::LocalGet(held), I::I32Const(number as i32)]);
                self.expr(item)?;
                self.add(I::ArraySet(info.backing));
            }
            self.add(I::LocalGet(held));
            self.free(ty, held);
        }
        self.new_array(info, I::I32Const(length));
        Flow::Continue(())
    }

    /// Puts an array without items on the stack.
    pub fn empty_array(&mut self, ty: &Type) {
        let info = self.context.layout.array(ty);
        self.add_all([I::I32Const(0), I::I32Const(0), I::I32Const(0)]);
        self.add_all([I::ArrayNewDefault(info.backing), I::StructNew(info.ty)]);
    }

    /// The three messages for an index that isn't there: for an array with no
    /// items, with one, and with more. The runtime chooses.
    pub fn no_item(&mut self, span: Span, with_help: bool) -> i32 {
        let marks = self.context.messages.marks;
        let many = Length::Many {
            length: marks.third,
            last: marks.last,
        };
        let messages = [Length::Zero, Length::One, many].map(|length| {
            let panic = panics::no_item(marks.first, &length, span);
            self.context.messages.add(&match with_help {
                true => panic.with_help(panics::USE_GET),
                false => panic,
            })
        });
        self.context.messages.table(&messages)
    }

    /// `base[index]`
    pub fn index(&mut self, base: &Expr, index: &Expr, expr: &Expr, how: Use) -> Flow {
        if let Type::Map(..) = base.ty {
            return self.map_index(base, index, expr, how);
        }
        self.eval_before(base, std::slice::from_ref(index))?;
        self.expr(index)?;
        let table = self.no_item(expr.span, true);
        self.add(I::I32Const(table));
        self.help(Helper::Item(base.ty.clone()));
        if how != Use::Peek {
            self.mark(&expr.ty);
        }
        Flow::Continue(())
    }

    /// `for item in array { ... }`
    pub fn for_each(&mut self, local: Option<LocalId>, array: &Expr, body: &Block) -> Flow {
        // The loop holds on to the array as it is now. If the body can
        // change the variable that it comes out of, it gets the flag, so
        // that the change makes a copy and the loop doesn't see it.
        let how = self.held(array, During::Body(body));
        self.eval(array, how)?;
        let info = self.context.layout.array(&array.ty);
        let ty = reference(info.ty);
        let (held, length, index) = (
            self.temp(ty),
            self.local(ValType::I32),
            self.local(ValType::I32),
        );
        self.add_all([
            I::LocalTee(held),
            field_get(info.ty, LENGTH),
            I::LocalSet(length),
        ]);
        self.add_all([I::I32Const(0), I::LocalSet(index)]);
        let exit = self.open(I::Block(BlockType::Empty));
        let round = self.open(I::Loop(BlockType::Empty));
        self.add_all([I::LocalGet(index), I::LocalGet(length), I::I32GeU]);
        self.add(I::BrIf(self.distance(exit)));
        if let Some(local) = local {
            self.add_all([
                I::LocalGet(held),
                field_get(info.ty, ITEMS),
                I::LocalGet(index),
            ]);
            self.item_get(info);
            // Now the array and the variable hold the item. If nothing can
            // change the array during the loop, then nothing can change the
            // item either, and it needs no flag as long as it stays here.
            match how {
                Use::Peek => self.lent.push(local),
                _ => self.mark(Self::item_type(&array.ty)),
            }
            self.declare(local);
        }
        self.round(exit, body);
        self.add_all([
            I::LocalGet(index),
            I::I32Const(1),
            I::I32Add,
            I::LocalSet(index),
        ]);
        self.add(I::Br(self.distance(round)));
        self.close();
        self.close();
        self.free(ty, held);
        Flow::Continue(())
    }

    // The functions.

    pub fn array_shape(&mut self, helper: &Helper) -> Shape {
        let int = ValType::I32;
        let long = ValType::I64;
        let any = reference(self.context.layout.any_array);
        if let Helper::Position = helper {
            return Shape::new("check an index", vec![any, long, int], Some(int));
        }
        let (Helper::Item(ty)
        | Helper::Push(ty)
        | Helper::Pop(ty)
        | Helper::Insert(ty)
        | Helper::Remove(ty)) = helper
        else {
            unreachable!("{helper:?} has nothing to do with arrays");
        };
        let info = self.context.layout.array(ty);
        let array = reference(info.ty);
        let name = self.context.type_name(ty);
        let with_item = |before: Vec<ValType>, after: Vec<ValType>| {
            before.into_iter().chain(info.item).chain(after).collect()
        };
        let (name, params, result) = match helper {
            Helper::Item(_) => (format!("item of {name}"), vec![array, long, int], info.item),
            Helper::Push(_) => (
                format!("push to {name}"),
                with_item(vec![array], vec![]),
                None,
            ),
            Helper::Pop(_) => {
                let option = Type::Option(Box::new(Self::item_type(ty).clone()));
                (
                    format!("pop from {name}"),
                    vec![array],
                    self.value_type(&option),
                )
            }
            Helper::Insert(_) => {
                let params = with_item(vec![array, long], vec![int]);
                (format!("insert into {name}"), params, None)
            }
            _ => (format!("remove from {name}"), vec![array, long, int], None),
        };
        Shape::new(name, params, result)
    }

    pub fn array_body(&mut self, helper: &Helper) {
        let int = ValType::I32;
        let any = self.context.layout.any_array;
        let panic_length = self.context.runtime.panic_length;
        match helper {
            // (array, index, messages): the position of the item, if there
            // is one. Otherwise the program stops.
            Helper::Position => {
                let length = [I::LocalGet(0), field_get(any, LENGTH), I::I64ExtendI32U];
                self.add(I::LocalGet(1));
                self.add_all(length.clone());
                // Without a sign, a negative index is a huge one.
                self.add(I::I64GeU);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(2), I::LocalGet(1), I::I64Const(0)]);
                self.add_all(length);
                self.add_all([I::Call(panic_length), I::Unreachable]);
                self.close();
                self.add_all([I::LocalGet(1), I::I32WrapI64]);
            }
            Helper::Item(ty) => {
                let info = self.context.layout.array(ty);
                self.add_all([I::LocalGet(0), field_get(info.ty, ITEMS)]);
                self.add_all([I::LocalGet(0), I::LocalGet(1), I::LocalGet(2)]);
                self.help(Helper::Position);
                self.item_get(info);
            }
            // (array, item)
            Helper::Push(ty) => {
                let info = self.context.layout.array(ty);
                let length = self.local(int);
                let items = self.grow_if_full(info, length);
                self.add_all([I::LocalGet(items), I::LocalGet(length)]);
                if info.item.is_some() {
                    self.add(I::LocalGet(1));
                }
                self.item_set(info);
                self.add_all([I::LocalGet(0), I::LocalGet(length), I::I32Const(1)]);
                self.add_all([I::I32Add, field_set(info.ty, LENGTH)]);
            }
            Helper::Pop(ty) => {
                let info = self.context.layout.array(ty);
                let option = Type::Option(Box::new(Self::item_type(ty).clone()));
                let length = self.local(int);
                self.add_all([I::LocalGet(0), field_get(info.ty, LENGTH)]);
                self.add_all([I::LocalTee(length), I::I32Eqz]);
                self.open(I::If(BlockType::Empty));
                self.add(I::I32Const(1));
                self.new_variant(1, &option);
                self.add(I::Return);
                self.close();
                self.add_all([I::LocalGet(0), I::LocalGet(length), I::I32Const(1)]);
                self.add_all([I::I32Sub, I::LocalTee(length), field_set(info.ty, LENGTH)]);
                self.add(I::I32Const(0));
                let last = [
                    I::LocalGet(0),
                    field_get(info.ty, ITEMS),
                    I::LocalGet(length),
                ];
                self.add_all(last.clone());
                self.item_get(info);
                self.new_variant(0, &option);
                self.add_all(last);
                self.item_clear(info);
            }
            // (array, index, item, messages)
            Helper::Insert(ty) => {
                let info = self.context.layout.array(ty);
                let messages = if info.item.is_some() { 3 } else { 2 };
                let (length, at) = (self.local(int), self.local(int));
                let items = self.grow_if_full(info, length);
                let long_length = [I::LocalGet(length), I::I64ExtendI32U];
                self.add(I::LocalGet(1));
                self.add_all(long_length.clone());
                // The end is a place too.
                self.add(I::I64GtU);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(messages), I::LocalGet(1), I::I64Const(0)]);
                self.add_all(long_length);
                self.add_all([I::Call(panic_length), I::Unreachable]);
                self.close();
                self.add_all([I::LocalGet(1), I::I32WrapI64, I::LocalSet(at)]);
                // The items behind the place move one step back.
                self.add_all([
                    I::LocalGet(items),
                    I::LocalGet(at),
                    I::I32Const(1),
                    I::I32Add,
                ]);
                self.add_all([I::LocalGet(items), I::LocalGet(at)]);
                self.add_all([I::LocalGet(length), I::LocalGet(at), I::I32Sub]);
                self.add(copy(info));
                self.add_all([I::LocalGet(items), I::LocalGet(at)]);
                if info.item.is_some() {
                    self.add(I::LocalGet(2));
                }
                self.item_set(info);
                self.add_all([I::LocalGet(0), I::LocalGet(length), I::I32Const(1)]);
                self.add_all([I::I32Add, field_set(info.ty, LENGTH)]);
            }
            // (array, index, messages)
            Helper::Remove(ty) => {
                let info = self.context.layout.array(ty);
                let (length, at) = (self.local(int), self.local(int));
                let items = self.local(reference(info.backing));
                self.add_all([I::LocalGet(0), I::LocalGet(1), I::LocalGet(2)]);
                self.help(Helper::Position);
                self.add(I::LocalSet(at));
                self.add_all([
                    I::LocalGet(0),
                    field_get(info.ty, ITEMS),
                    I::LocalSet(items),
                ]);
                self.add_all([I::LocalGet(0), field_get(info.ty, LENGTH)]);
                self.add_all([I::I32Const(1), I::I32Sub, I::LocalSet(length)]);
                // The items behind it move one step forward.
                self.add_all([I::LocalGet(items), I::LocalGet(at)]);
                self.add_all([
                    I::LocalGet(items),
                    I::LocalGet(at),
                    I::I32Const(1),
                    I::I32Add,
                ]);
                self.add_all([I::LocalGet(length), I::LocalGet(at), I::I32Sub]);
                self.add(copy(info));
                self.add_all([I::LocalGet(items), I::LocalGet(length)]);
                self.item_clear(info);
                self.add_all([
                    I::LocalGet(0),
                    I::LocalGet(length),
                    field_set(info.ty, LENGTH),
                ]);
            }
            _ => unreachable!("{helper:?} has nothing to do with arrays"),
        }
    }

    /// Reads the length of the array in the first parameter into `length`. If
    /// there is no room for one more item, the items move to an object that is
    /// twice as big, so that a row of pushes copies each item only a few
    /// times. Gives back the variable with the object.
    fn grow_if_full(&mut self, info: ArrayInfo, length: u32) -> u32 {
        let items = self.local(reference(info.backing));
        let bigger = self.local(reference(info.backing));
        let room = self.local(ValType::I32);
        self.add_all([
            I::LocalGet(0),
            field_get(info.ty, LENGTH),
            I::LocalSet(length),
        ]);
        self.add_all([
            I::LocalGet(0),
            field_get(info.ty, ITEMS),
            I::LocalTee(items),
        ]);
        self.add_all([I::ArrayLen, I::LocalGet(length), I::I32Eq]);
        self.open(I::If(BlockType::Empty));
        self.add_all([
            I::LocalGet(length),
            I::I32Const(1),
            I::I32Shl,
            I::LocalTee(room),
        ]);
        self.add_all([
            I::I32Const(MIN_ROOM),
            I::LocalGet(room),
            I::I32Const(MIN_ROOM),
        ]);
        self.add_all([I::I32GtU, I::Select]);
        self.add_all([I::ArrayNewDefault(info.backing), I::LocalTee(bigger)]);
        self.add_all([I::I32Const(0), I::LocalGet(items), I::I32Const(0)]);
        self.add_all([I::LocalGet(length), copy(info)]);
        self.add_all([
            I::LocalGet(0),
            I::LocalGet(bigger),
            field_set(info.ty, ITEMS),
        ]);
        self.add_all([I::LocalGet(bigger), I::LocalSet(items)]);
        self.close();
        items
    }

    // Copy on write.

    /// The type of the object behind an array or a struct.
    pub fn flagged_type(&mut self, ty: &Type) -> u32 {
        match ty {
            Type::Array(_) => self.context.layout.array(ty).ty,
            Type::Struct(id) => self.context.layout.structure(*id).ty,
            Type::Map(..) => self.context.layout.map(ty).ty,
            _ => unreachable!("{ty:?} has no flag"),
        }
    }

    pub fn unique_shape(&mut self, ty: &Type) -> Shape {
        let value = self.value_type(ty).expect("arrays and structs are objects");
        Shape::new(
            format!("{} of one's own", self.context.type_name(ty)),
            vec![value],
            Some(value),
        )
    }

    /// Gives back the array or struct in the first parameter if nobody else
    /// can hold it. Otherwise it gives back a copy, which is then free to
    /// change. The arrays and structs directly inside are in the old one and
    /// in the copy now, so they get the flag.
    pub fn unique_body(&mut self, ty: &Type) {
        let object = self.flagged_type(ty);
        self.add_all([I::LocalGet(0), field_get(object, SHARED), I::I32Eqz]);
        self.open(I::If(BlockType::Empty));
        self.add_all([I::LocalGet(0), I::Return]);
        self.close();
        let copied = match ty {
            Type::Array(item) => {
                let info = self.context.layout.array(ty);
                let (length, index) = (self.local(ValType::I32), self.local(ValType::I32));
                let items = self.local(reference(info.backing));
                self.add_all([
                    I::LocalGet(0),
                    field_get(info.ty, LENGTH),
                    I::LocalTee(length),
                ]);
                self.add_all([I::ArrayNewDefault(info.backing), I::LocalTee(items)]);
                self.add_all([I::I32Const(0), I::LocalGet(0), field_get(info.ty, ITEMS)]);
                self.add_all([I::I32Const(0), I::LocalGet(length), copy(info)]);
                if crate::layout::Layout::is_flagged(item) {
                    let inside = self.flagged_type(item);
                    self.count_up(index, length, |code| {
                        code.add_all([I::LocalGet(items), I::LocalGet(index)]);
                        code.add_all([I::ArrayGet(info.backing), I::I32Const(1)]);
                        code.add(field_set(inside, SHARED));
                    });
                }
                self.add_all([I::I32Const(0), I::LocalGet(length), I::LocalGet(items)]);
                self.add(I::StructNew(info.ty));
                vec![I::LocalGet(length), I::I64ExtendI32U]
            }
            Type::Struct(id) => {
                let info = self.context.layout.structure(*id);
                let fields = &self.context.program.structs[id.0].fields;
                self.add(I::I32Const(0));
                for (number, field) in fields.iter().enumerate() {
                    let Some((place, _)) = info.fields[number] else {
                        continue;
                    };
                    self.add_all([I::LocalGet(0), field_get(info.ty, place)]);
                    if crate::layout::Layout::is_flagged(&field.ty) {
                        self.mark(&field.ty);
                    }
                }
                self.add(I::StructNew(info.ty));
                vec![I::I64Const(fields.len() as i64)]
            }
            Type::Map(..) => {
                self.unique_map(ty);
                let info = self.context.layout.map(ty);
                vec![I::LocalGet(0), field_get(info.ty, LENGTH), I::I64ExtendI32U]
            }
            _ => unreachable!("{ty:?} has no flag"),
        };
        // Tests count the copied items, to find copies that nobody needed.
        if let Some(counter) = self.context.copied {
            self.add(I::GlobalGet(counter));
            self.instructions_from(copied);
            self.add_all([I::I64Add, I::GlobalSet(counter)]);
        }
    }

    /// For `Write`: `[1, 2, 3]`. The parameters are the growing text and the
    /// array.
    pub fn write_array(&mut self, ty: &Type) {
        let info = self.context.layout.array(ty);
        let (length, index) = (self.local(ValType::I32), self.local(ValType::I32));
        self.write_known("[");
        self.add_all([
            I::LocalGet(1),
            field_get(info.ty, LENGTH),
            I::LocalSet(length),
        ]);
        self.count_up(index, length, |code| {
            code.add(I::LocalGet(index));
            code.open(I::If(BlockType::Empty));
            code.write_known(", ");
            code.close();
            code.add_all([I::LocalGet(0), I::LocalGet(1), field_get(info.ty, ITEMS)]);
            code.add(I::LocalGet(index));
            code.item_get(info);
            code.help(Helper::Write(Self::item_type(ty).clone()));
        });
        self.write_known("]");
    }
}

/// Copies items from one object to another one, or inside of one.
fn copy(info: ArrayInfo) -> I<'static> {
    I::ArrayCopy {
        array_type_index_dst: info.backing,
        array_type_index_src: info.backing,
    }
}
