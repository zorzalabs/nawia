//! Maps. A map is an object with the flag for copy on write and its length,
//! like an array. Then come a row of keys and a row of values, in the order
//! in which the keys were added, and a table of slots that finds a key fast.
//!
//! A slot holds the position of a key plus one, 0 if it is empty, or -1 if
//! its key was taken out. A key starts its search at the slot that its hash
//! points to, and goes on to the next slot until it finds itself or an empty
//! one (linear probing). A slot of a key that is gone doesn't end a search.
//!
//! Taking a key out leaves a hole in the rows, so nothing has to move. A row
//! of bytes marks the holes, and everything that walks over a map skips
//! them. `end` is where the next key goes. When the rows or the slots are
//! full, both are made again, without the holes. `remove` does the same when
//! there are more holes than keys. The slots are always more
//! than twice as many as the positions up to `end`, so a search soon comes
//! to an empty one.

use nawia_diagnostics::Span;
use nawia_interp::panics;
use nawia_types::tree::Expr;
use nawia_types::{Method, Type};
use wasm_encoder::{BlockType, Instruction as I, ValType};

use crate::function::{Builder, Flow, Use, field_get, field_set};
use crate::helpers::{Helper, Shape};
use crate::layout::{LENGTH, Layout, MapInfo, SHARED, reference};
use crate::reach::During;

/// The field of a map with the object that holds its keys.
pub(crate) const KEYS: u32 = 2;
/// The field with the object that holds its values.
pub(crate) const VALUES: u32 = 3;
/// The field with the object that holds its slots.
const SLOTS: u32 = 4;
/// The field with the bytes that mark the holes: 1 for a key that is gone.
const GONE: u32 = 5;
/// The field with the position where the next key goes.
const END: u32 = 6;

/// A slot whose key was taken out.
const REMOVED: i32 = -1;
/// The fewest slots that a map with keys gets.
const MIN_SLOTS: i32 = 8;
/// The smallest room that the rows get.
const MIN_ROOM: i32 = 4;
/// Holes are cleaned up by `remove` only in rows longer than this, so that a
/// small map that changes all the time isn't made again all the time. The
/// interpreter has the same rule.
const MIN_CLEANED: i32 = 16;

/// A method for maps of one type, and with a function of one type for
/// `each`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MapMethod {
    pub method: Method,
    /// The type of the map.
    pub map: Type,
    /// The types of what is in the `( )`.
    pub args: Vec<Type>,
    pub result: Type,
}

/// The types of the keys and of the values of a map type.
pub(crate) fn parts(ty: &Type) -> (&Type, &Type) {
    match ty {
        Type::Map(key, value) | Type::MapEntry(key, value) => (key, value),
        _ => unreachable!("{ty:?} is no map"),
    }
}

impl Builder<'_, '_> {
    /// Puts a map without keys on the stack.
    pub fn empty_map(&mut self, ty: &Type) {
        let info = self.context.layout.map(ty);
        let bytes = self.context.layout.string;
        self.add_all([I::I32Const(0), I::I32Const(0)]);
        self.add_all([I::I32Const(0), I::ArrayNewDefault(info.keys.backing)]);
        self.add_all([I::I32Const(0), I::ArrayNewDefault(info.values.backing)]);
        // One slot, which is empty, so that a search has somewhere to look.
        self.add_all([I::I32Const(1), I::ArrayNewDefault(info.slots)]);
        self.add_all([I::I32Const(0), I::ArrayNewDefault(bytes), I::I32Const(0)]);
        self.add(I::StructNew(info.ty));
    }

    /// `["a": 1, "b": 2]`. Each key is worked out before its value. If two
    /// keys are the same, the later value wins.
    pub fn map_literal(&mut self, entries: &[(Expr, Expr)], ty: &Type) -> Flow {
        let info = self.context.layout.map(ty);
        let map_type = reference(info.ty);
        let (map, at) = (self.temp(map_type), self.temp(ValType::I32));
        self.empty_map(ty);
        self.add(I::LocalSet(map));
        for (key, value) in entries {
            self.add(I::LocalGet(map));
            self.expr(key)?;
            self.help(Helper::MapAdd(ty.clone()));
            self.add(I::LocalSet(at));
            // Adding can give the map new rows, so this comes after it.
            self.add_all([
                I::LocalGet(map),
                field_get(info.ty, VALUES),
                I::LocalGet(at),
            ]);
            self.expr(value)?;
            self.item_set(info.values);
        }
        self.add(I::LocalGet(map));
        self.free(ValType::I32, at);
        self.free(map_type, map);
        Flow::Continue(())
    }

    /// `map[key]`. `expr` is all of it.
    pub fn map_index(&mut self, base: &Expr, key: &Expr, expr: &Expr, how: Use) -> Flow {
        self.eval_before(base, std::slice::from_ref(key))?;
        self.expr(key)?;
        let table = self.no_key(expr.span);
        self.add(I::I32Const(table));
        self.help(Helper::MapValueAt(base.ty.clone()));
        if how != Use::Peek {
            self.mark(&expr.ty);
        }
        Flow::Continue(())
    }

    /// The messages for a key that a map doesn't have. The runtime puts the
    /// key in.
    pub fn no_key(&mut self, span: Span) -> i32 {
        let label = self.context.messages.marks.label.to_string();
        self.text_table(|_, _| panics::no_key(&label, span))
    }

    /// Calls a method that only looks at its map. `expr` is the whole call.
    pub fn map_method(
        &mut self,
        method: Method,
        receiver: &Expr,
        args: &[Expr],
        expr: &Expr,
    ) -> Flow {
        // As for arrays: `each` walks over the map while its function runs.
        let how = self.held(receiver, During::Call(args));
        self.eval(receiver, how)?;
        for arg in args {
            match method {
                Method::MapGet | Method::MapContainsKey => self.eval(arg, Use::Peek)?,
                _ => self.expr(arg)?,
            }
        }
        self.help(Helper::MapMethod(MapMethod {
            method,
            map: receiver.ty.clone(),
            args: args.iter().map(|arg| arg.ty.clone()).collect(),
            result: expr.ty.clone(),
        }));
        Flow::Continue(())
    }

    /// Turns the key on the stack into a number that says where its search
    /// starts. Equal keys get equal numbers.
    fn hash(&mut self, key: &Type) {
        match key {
            // The high half of a product with an odd number mixes all bits.
            Type::Int => self.add_all([
                I::I64Const(0x9E37_79B9_7F4A_7C15_u64 as i64),
                I::I64Mul,
                I::I64Const(32),
                I::I64ShrU,
                I::I32WrapI64,
            ]),
            Type::Bool => {}
            Type::String => self.help(Helper::HashString),
            _ => unreachable!("the checker allows only these types as keys"),
        }
    }

    /// Puts the key at the position in the variable `at` on the stack. The
    /// map is in the variable `map`.
    fn key_at(&mut self, info: MapInfo, map: u32, at: u32) {
        self.add_all([I::LocalGet(map), field_get(info.ty, KEYS), I::LocalGet(at)]);
        self.item_get(info.keys);
    }

    /// The same for the value.
    fn value_at(&mut self, info: MapInfo, map: u32, at: u32) {
        self.add_all([
            I::LocalGet(map),
            field_get(info.ty, VALUES),
            I::LocalGet(at),
        ]);
        self.item_get(info.values);
    }

    /// Runs `body` for each position of the map in the variable `map` that
    /// has a key, in order. The position is in the variable `at`.
    fn walk(&mut self, info: MapInfo, map: u32, at: u32, body: impl FnOnce(&mut Self)) {
        let end = self.local(ValType::I32);
        let bytes = self.context.layout.string;
        self.add_all([I::LocalGet(map), field_get(info.ty, END), I::LocalSet(end)]);
        self.count_up(at, end, |code| {
            let hole = code.open(I::Block(BlockType::Empty));
            code.add_all([I::LocalGet(map), field_get(info.ty, GONE), I::LocalGet(at)]);
            code.add(I::ArrayGetU(bytes));
            code.add(I::BrIf(code.distance(hole)));
            body(code);
            code.close();
        });
    }

    /// Puts a new object for a row on the stack, of the type `row`, with
    /// room for `room` items. The first `length` items come from the field
    /// `field` of the map in the variable `map`.
    fn copy_row(&mut self, info: MapInfo, row: u32, field: u32, length: u32, room: u32) {
        let new = self.temp(reference(row));
        self.add_all([I::LocalGet(room), I::ArrayNewDefault(row), I::LocalTee(new)]);
        self.add_all([I::I32Const(0), I::LocalGet(0), field_get(info.ty, field)]);
        self.add_all([I::I32Const(0), I::LocalGet(length), copy(row)]);
        self.add(I::LocalGet(new));
        self.free(reference(row), new);
    }

    /// Puts a number on the stack: the slots of the map in the first
    /// parameter, minus one. A hash and this number give a slot.
    fn mask(&mut self, info: MapInfo) {
        self.add_all([I::LocalGet(0), field_get(info.ty, SLOTS), I::ArrayLen]);
        self.add_all([I::I32Const(1), I::I32Sub]);
    }

    // The functions.

    pub fn map_shape(&mut self, helper: &Helper) -> Shape {
        let int = ValType::I32;
        if let Helper::HashString = helper {
            let string = reference(self.context.layout.string);
            return Shape::new("hash of a String", vec![string], Some(int));
        }
        if let Helper::MapMethod(call) = helper {
            let info = self.context.layout.map(&call.map);
            let mut params = vec![reference(info.ty)];
            params.extend(call.args.iter().filter_map(|ty| self.value_type(ty)));
            let name = self.context.type_name(&call.map);
            return Shape::new(
                format!("{name}.{}", call.method.name()),
                params,
                self.value_type(&call.result),
            );
        }
        let (Helper::MapSlotOf(ty)
        | Helper::MapFind(ty)
        | Helper::MapAdd(ty)
        | Helper::MapAt(ty)
        | Helper::MapValueAt(ty)
        | Helper::MapSlot(ty)
        | Helper::MapRebuild(ty)
        | Helper::MapRemove(ty)) = helper
        else {
            unreachable!("{helper:?} has nothing to do with maps");
        };
        let info = self.context.layout.map(ty);
        let map = reference(info.ty);
        let (key, value) = parts(ty);
        let key = self.value_type(key).expect("keys are never `()`");
        let name = self.context.type_name(ty);
        let (what, params, result) = match helper {
            Helper::MapSlotOf(_) => ("find the slot in", vec![map, key], Some(int)),
            Helper::MapFind(_) => ("find in", vec![map, key], Some(int)),
            Helper::MapAdd(_) => ("add to", vec![map, key], Some(int)),
            Helper::MapAt(_) => ("check a key of", vec![map, key, int], Some(int)),
            Helper::MapValueAt(_) => {
                let value = self.value_type(value);
                ("value in", vec![map, key, int], value)
            }
            Helper::MapSlot(_) => ("give a slot in", vec![map, int], None),
            Helper::MapRebuild(_) => ("make the rows of", vec![map], None),
            _ => ("remove from", vec![map, key], None),
        };
        Shape::new(format!("{what} {name}"), params, result)
    }

    pub fn map_body(&mut self, helper: &Helper) {
        let int = ValType::I32;
        if let Helper::HashString = helper {
            // FNV-1a, a simple hash that is good enough for this.
            let string = self.context.layout.string;
            let (hash, index, length) = (self.local(int), self.local(int), self.local(int));
            self.add_all([I::I32Const(0x811C_9DC5_u32 as i32), I::LocalSet(hash)]);
            self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalSet(length)]);
            self.count_up(index, length, |code| {
                code.add_all([I::LocalGet(hash), I::LocalGet(0), I::LocalGet(index)]);
                code.add_all([I::ArrayGetU(string), I::I32Xor]);
                code.add_all([I::I32Const(0x0100_0193), I::I32Mul, I::LocalSet(hash)]);
            });
            self.add(I::LocalGet(hash));
            return;
        }
        if let Helper::MapMethod(call) = helper {
            return self.map_method_body(call);
        }
        let (Helper::MapSlotOf(ty)
        | Helper::MapFind(ty)
        | Helper::MapAdd(ty)
        | Helper::MapAt(ty)
        | Helper::MapValueAt(ty)
        | Helper::MapSlot(ty)
        | Helper::MapRebuild(ty)
        | Helper::MapRemove(ty)) = helper
        else {
            unreachable!("{helper:?} has nothing to do with maps");
        };
        let info = self.context.layout.map(ty);
        let key = parts(ty).0.clone();
        let bytes = self.context.layout.string;
        let slot_get = |code: &mut Self, slot: u32| {
            code.add_all([I::LocalGet(0), field_get(info.ty, SLOTS), I::LocalGet(slot)]);
            code.add(I::ArrayGet(info.slots));
        };
        match helper {
            // (map, key): the slot of the key, or -1.
            Helper::MapSlotOf(_) => {
                let (mask, slot, found) = (self.local(int), self.local(int), self.local(int));
                self.mask(info);
                self.add(I::LocalSet(mask));
                self.add(I::LocalGet(1));
                self.hash(&key);
                self.add_all([I::LocalGet(mask), I::I32And, I::LocalSet(slot)]);
                let round = self.open(I::Loop(BlockType::Empty));
                let next = self.open(I::Block(BlockType::Empty));
                slot_get(self, slot);
                self.add_all([I::LocalTee(found), I::I32Eqz]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::I32Const(-1), I::Return]);
                self.close();
                self.add_all([I::LocalGet(found), I::I32Const(REMOVED), I::I32Eq]);
                self.add(I::BrIf(self.distance(next)));
                self.add_all([
                    I::LocalGet(found),
                    I::I32Const(1),
                    I::I32Sub,
                    I::LocalSet(found),
                ]);
                self.key_at(info, 0, found);
                self.add(I::LocalGet(1));
                self.equal(&key);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(slot), I::Return]);
                self.close();
                self.close();
                self.add_all([I::LocalGet(slot), I::I32Const(1), I::I32Add]);
                self.add_all([I::LocalGet(mask), I::I32And, I::LocalSet(slot)]);
                self.add(I::Br(self.distance(round)));
                self.close();
                self.add(I::Unreachable);
            }
            // (map, key): the position of the key, or -1.
            Helper::MapFind(_) => {
                let slot = self.local(int);
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::MapSlotOf(ty.clone()));
                self.add_all([I::LocalTee(slot), I::I32Const(0), I::I32LtS]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::I32Const(-1), I::Return]);
                self.close();
                slot_get(self, slot);
                self.add_all([I::I32Const(1), I::I32Sub]);
            }
            // (map, position): puts the position into the first empty slot
            // from the one of its key on.
            Helper::MapSlot(_) => {
                let (mask, slot) = (self.local(int), self.local(int));
                self.mask(info);
                self.add(I::LocalSet(mask));
                self.key_at(info, 0, 1);
                self.hash(&key);
                self.add_all([I::LocalGet(mask), I::I32And, I::LocalSet(slot)]);
                let round = self.open(I::Loop(BlockType::Empty));
                slot_get(self, slot);
                self.add(I::I32Eqz);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(0), field_get(info.ty, SLOTS), I::LocalGet(slot)]);
                self.add_all([I::LocalGet(1), I::I32Const(1), I::I32Add]);
                self.add_all([I::ArraySet(info.slots), I::Return]);
                self.close();
                self.add_all([I::LocalGet(slot), I::I32Const(1), I::I32Add]);
                self.add_all([I::LocalGet(mask), I::I32And, I::LocalSet(slot)]);
                self.add(I::Br(self.distance(round)));
                self.close();
            }
            // (map): new rows without holes, with room for twice as many keys
            // as there are, and new slots, more than twice as many as there
            // will be keys after one more.
            Helper::MapRebuild(_) => {
                let (length, room, count) = (self.local(int), self.local(int), self.local(int));
                let (at, kept) = (self.local(int), self.local(int));
                let keys = self.local(reference(info.keys.backing));
                let values = self.local(reference(info.values.backing));
                self.add_all([
                    I::LocalGet(0),
                    field_get(info.ty, LENGTH),
                    I::LocalTee(length),
                ]);
                self.add_all([I::I32Const(1), I::I32Shl, I::LocalTee(room)]);
                self.add_all([
                    I::I32Const(MIN_ROOM),
                    I::LocalGet(room),
                    I::I32Const(MIN_ROOM),
                ]);
                self.add_all([I::I32GtU, I::Select, I::LocalSet(room)]);
                if let Some(largest) = self.context.map_room {
                    self.add_all([I::GlobalGet(largest), I::LocalGet(room)]);
                    self.add_all([I::GlobalGet(largest), I::LocalGet(room), I::I32GtU]);
                    self.add_all([I::Select, I::GlobalSet(largest)]);
                }
                self.add_all([I::LocalGet(room), I::ArrayNewDefault(info.keys.backing)]);
                self.add(I::LocalSet(keys));
                self.add_all([I::LocalGet(room), I::ArrayNewDefault(info.values.backing)]);
                self.add(I::LocalSet(values));
                self.add_all([I::I32Const(0), I::LocalSet(kept)]);
                self.walk(info, 0, at, |code| {
                    code.add_all([I::LocalGet(keys), I::LocalGet(kept)]);
                    code.key_at(info, 0, at);
                    code.item_set(info.keys);
                    code.add_all([I::LocalGet(values), I::LocalGet(kept)]);
                    code.value_at(info, 0, at);
                    code.item_set(info.values);
                    code.add_all([I::LocalGet(kept), I::I32Const(1), I::I32Add]);
                    code.add(I::LocalSet(kept));
                });
                self.add_all([I::LocalGet(0), I::LocalGet(keys), field_set(info.ty, KEYS)]);
                self.add_all([
                    I::LocalGet(0),
                    I::LocalGet(values),
                    field_set(info.ty, VALUES),
                ]);
                self.add_all([I::LocalGet(0), I::LocalGet(room), I::ArrayNewDefault(bytes)]);
                self.add(field_set(info.ty, GONE));
                self.add_all([I::LocalGet(0), I::LocalGet(length), field_set(info.ty, END)]);
                self.add_all([I::I32Const(MIN_SLOTS), I::LocalSet(count)]);
                let exit = self.open(I::Block(BlockType::Empty));
                let round = self.open(I::Loop(BlockType::Empty));
                self.add_all([I::LocalGet(count), I::LocalGet(length), I::I32Const(1)]);
                self.add_all([I::I32Add, I::I32Const(1), I::I32Shl, I::I32GtU]);
                self.add(I::BrIf(self.distance(exit)));
                self.add_all([
                    I::LocalGet(count),
                    I::I32Const(1),
                    I::I32Shl,
                    I::LocalSet(count),
                ]);
                self.add(I::Br(self.distance(round)));
                self.close();
                self.close();
                self.add_all([I::LocalGet(0), I::LocalGet(count)]);
                self.add_all([I::ArrayNewDefault(info.slots), field_set(info.ty, SLOTS)]);
                self.count_up(at, length, |code| {
                    code.add_all([I::LocalGet(0), I::LocalGet(at)]);
                    code.help(Helper::MapSlot(ty.clone()));
                });
            }
            // (map, key): the position of the key. A new key goes to the
            // end, and its value is empty until the caller puts one there.
            Helper::MapAdd(_) => {
                let (found, end) = (self.local(int), self.local(int));
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::MapFind(ty.clone()));
                self.add_all([I::LocalTee(found), I::I32Const(0), I::I32GeS]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(found), I::Return]);
                self.close();
                // Every position up to the end has a slot, also those of keys
                // that are gone. So the slots are full when the rows are.
                self.add_all([I::LocalGet(0), field_get(info.ty, END), I::LocalTee(end)]);
                self.add_all([
                    I::LocalGet(0),
                    field_get(info.ty, KEYS),
                    I::ArrayLen,
                    I::I32Eq,
                ]);
                self.add_all([I::LocalGet(0), field_get(info.ty, SLOTS), I::ArrayLen]);
                self.add_all([I::LocalGet(end), I::I32Const(1), I::I32Add]);
                self.add_all([I::I32Const(1), I::I32Shl, I::I32LeU, I::I32Or]);
                self.open(I::If(BlockType::Empty));
                self.add(I::LocalGet(0));
                self.help(Helper::MapRebuild(ty.clone()));
                self.add_all([I::LocalGet(0), field_get(info.ty, END), I::LocalSet(end)]);
                self.close();
                self.add_all([I::LocalGet(0), field_get(info.ty, KEYS), I::LocalGet(end)]);
                self.add(I::LocalGet(1));
                self.item_set(info.keys);
                self.add_all([I::LocalGet(0), I::LocalGet(end), I::I32Const(1), I::I32Add]);
                self.add(field_set(info.ty, END));
                self.add_all([I::LocalGet(0), I::LocalGet(0), field_get(info.ty, LENGTH)]);
                self.add_all([I::I32Const(1), I::I32Add, field_set(info.ty, LENGTH)]);
                self.add_all([I::LocalGet(0), I::LocalGet(end)]);
                self.help(Helper::MapSlot(ty.clone()));
                self.add(I::LocalGet(end));
            }
            // (map, key, messages): the position of the key. If the map
            // doesn't have it, the program stops.
            Helper::MapAt(_) => {
                let found = self.local(int);
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::MapFind(ty.clone()));
                self.add_all([I::LocalTee(found), I::I32Const(0), I::I32GeS]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(found), I::Return]);
                self.close();
                // The message has no text of the program, and the key as it
                // looks inside of a value, so a String gets quotes.
                self.string("");
                let text = self.local(reference(self.context.layout.text));
                self.new_text();
                self.add_all([I::LocalTee(text), I::LocalGet(1)]);
                self.help(Helper::Write(key.clone()));
                self.add(I::LocalGet(text));
                self.help(Helper::Finish);
                self.stop_with_text(Some(&Type::String), I::LocalGet(2));
            }
            // (map, key, messages)
            Helper::MapValueAt(_) => {
                let at = self.local(int);
                self.add_all([I::LocalGet(0), I::LocalGet(1), I::LocalGet(2)]);
                self.help(Helper::MapAt(ty.clone()));
                self.add(I::LocalSet(at));
                self.value_at(info, 0, at);
            }
            // (map, key): leaves a hole where the key was.
            Helper::MapRemove(_) => {
                let (slot, at) = (self.local(int), self.local(int));
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::MapSlotOf(ty.clone()));
                self.add_all([I::LocalTee(slot), I::I32Const(0), I::I32LtS]);
                self.open(I::If(BlockType::Empty));
                self.add(I::Return);
                self.close();
                slot_get(self, slot);
                self.add_all([I::I32Const(1), I::I32Sub, I::LocalSet(at)]);
                self.add_all([I::LocalGet(0), field_get(info.ty, SLOTS), I::LocalGet(slot)]);
                self.add_all([I::I32Const(REMOVED), I::ArraySet(info.slots)]);
                self.add_all([I::LocalGet(0), field_get(info.ty, GONE), I::LocalGet(at)]);
                self.add_all([I::I32Const(1), I::ArraySet(bytes)]);
                // So that the engine can free them.
                for (row, field) in [(info.keys, KEYS), (info.values, VALUES)] {
                    self.add_all([I::LocalGet(0), field_get(info.ty, field), I::LocalGet(at)]);
                    self.item_clear(row);
                }
                self.add_all([I::LocalGet(0), I::LocalGet(0), field_get(info.ty, LENGTH)]);
                self.add_all([I::I32Const(1), I::I32Sub, field_set(info.ty, LENGTH)]);
                // With more holes than keys, the rows are made again. So a
                // map that shrinks gives its room back, and a walk doesn't
                // step over many holes. That happens at most once for each
                // key that was added, so `remove` stays fast on average.
                self.add_all([
                    I::LocalGet(0),
                    field_get(info.ty, END),
                    I::I32Const(MIN_CLEANED),
                ]);
                self.add_all([I::I32GtU, I::LocalGet(0), field_get(info.ty, END)]);
                self.add_all([I::LocalGet(0), field_get(info.ty, LENGTH), I::I32Sub]);
                self.add_all([
                    I::LocalGet(0),
                    field_get(info.ty, LENGTH),
                    I::I32GtU,
                    I::I32And,
                ]);
                self.open(I::If(BlockType::Empty));
                self.add(I::LocalGet(0));
                self.help(Helper::MapRebuild(ty.clone()));
                self.close();
            }
            _ => unreachable!("handled above"),
        }
    }

    fn map_method_body(&mut self, call: &MapMethod) {
        let info = self.context.layout.map(&call.map);
        let (key, value) = parts(&call.map);
        let (key, value) = (key.clone(), value.clone());
        let int = ValType::I32;
        let (at, kept) = (self.local(int), self.local(int));
        let find = |code: &mut Self| {
            code.add_all([I::LocalGet(0), I::LocalGet(1)]);
            code.help(Helper::MapFind(call.map.clone()));
        };
        // Makes a new array of the type of the result, with one item for
        // each key. `item` puts the item for the position `at` on the stack.
        let collect = |code: &mut Self, item: &dyn Fn(&mut Self)| {
            let out = code.context.layout.array(&call.result);
            let items = code.local(reference(out.backing));
            code.add_all([I::LocalGet(0), field_get(info.ty, LENGTH)]);
            code.add_all([I::ArrayNewDefault(out.backing), I::LocalSet(items)]);
            code.add_all([I::I32Const(0), I::LocalSet(kept)]);
            code.walk(info, 0, at, |code| {
                code.add_all([I::LocalGet(items), I::LocalGet(kept)]);
                item(code);
                code.item_set(out);
                code.add_all([I::LocalGet(kept), I::I32Const(1), I::I32Add]);
                code.add(I::LocalSet(kept));
            });
            code.add_all([I::I32Const(0), I::LocalGet(kept), I::LocalGet(items)]);
            code.add(I::StructNew(out.ty));
        };
        match call.method {
            Method::MapGet => {
                let result = self.block_type(&call.result);
                find(self);
                self.add_all([I::LocalTee(at), I::I32Const(0), I::I32LtS]);
                self.open(I::If(result));
                self.add(I::I32Const(1));
                self.new_variant(1, &call.result);
                self.add_all([I::Else, I::I32Const(0)]);
                self.value_at(info, 0, at);
                // The map and the Option hold it now.
                self.mark(&value);
                self.new_variant(0, &call.result);
                self.close();
            }
            Method::MapContainsKey => {
                find(self);
                self.add_all([I::I32Const(0), I::I32GeS]);
            }
            Method::MapKeys => collect(self, &|code| code.key_at(info, 0, at)),
            // The values are in the map and in the new array now.
            Method::MapValues => collect(self, &|code| {
                code.value_at(info, 0, at);
                code.mark(&value);
            }),
            Method::MapEntries => {
                let entry = (self.context.layout)
                    .entry(&Type::MapEntry(Box::new(key), Box::new(value.clone())));
                collect(self, &|code| {
                    code.key_at(info, 0, at);
                    code.value_at(info, 0, at);
                    code.mark(&value);
                    code.add(I::StructNew(entry.ty));
                });
            }
            // The map is held as it was when the walk started, as for arrays.
            Method::MapEach => {
                if self.value_type(&call.args[0]).is_none() {
                    unreachable!("a function is an object");
                }
                self.walk(info, 0, at, |code| {
                    code.add(I::LocalGet(1));
                    code.key_at(info, 0, at);
                    code.value_at(info, 0, at);
                    code.mark(&value);
                    code.call_held(1, &call.args[0]);
                });
            }
            _ => unreachable!("`{}` is no method of a map that looks", call.method.name()),
        }
    }

    // Copy on write, text and `==`.

    /// The part of `Unique` for maps: a copy of the map in the first
    /// parameter, with the same positions and slots.
    pub fn unique_map(&mut self, ty: &Type) {
        let info = self.context.layout.map(ty);
        let value = parts(ty).1.clone();
        let bytes = self.context.layout.string;
        let int = ValType::I32;
        let (end, at, slots) = (self.local(int), self.local(int), self.local(int));
        self.add_all([I::LocalGet(0), field_get(info.ty, END), I::LocalSet(end)]);
        // The values are in the old map and in the copy.
        if Layout::is_flagged(&value) {
            let inside = self.flagged_type(&value);
            self.walk(info, 0, at, |code| {
                code.value_at(info, 0, at);
                code.add_all([I::I32Const(1), field_set(inside, SHARED)]);
            });
        }
        self.add_all([I::I32Const(0), I::LocalGet(0), field_get(info.ty, LENGTH)]);
        self.copy_row(info, info.keys.backing, KEYS, end, end);
        self.copy_row(info, info.values.backing, VALUES, end, end);
        self.add_all([I::LocalGet(0), field_get(info.ty, SLOTS), I::ArrayLen]);
        self.add(I::LocalSet(slots));
        self.copy_row(info, info.slots, SLOTS, slots, slots);
        self.copy_row(info, bytes, GONE, end, end);
        self.add_all([I::LocalGet(end), I::StructNew(info.ty)]);
    }

    /// For `Write`: `["a": 1, "b": 2]`, or `[:]`. The parameters are the
    /// growing text and the map.
    pub fn write_map(&mut self, ty: &Type) {
        let info = self.context.layout.map(ty);
        let (key, value) = parts(ty);
        let (key, value) = (key.clone(), value.clone());
        let (at, written) = (self.local(ValType::I32), self.local(ValType::I32));
        self.add_all([I::LocalGet(1), field_get(info.ty, LENGTH), I::I32Eqz]);
        self.open(I::If(BlockType::Empty));
        self.write_known("[:]");
        self.add(I::Return);
        self.close();
        self.write_known("[");
        self.walk(info, 1, at, |code| {
            code.add(I::LocalGet(written));
            code.open(I::If(BlockType::Empty));
            code.write_known(", ");
            code.close();
            code.add_all([I::I32Const(1), I::LocalSet(written)]);
            code.add(I::LocalGet(0));
            code.key_at(info, 1, at);
            code.help(Helper::Write(key.clone()));
            code.write_known(": ");
            code.add(I::LocalGet(0));
            code.value_at(info, 1, at);
            code.help(Helper::Write(value.clone()));
        });
        self.write_known("]");
    }

    /// For `Write`: `MapEntry { key: "a", value: 1 }`.
    pub fn write_entry(&mut self, ty: &Type) {
        let info = self.context.layout.entry(ty);
        let (key, value) = parts(ty);
        let parts = [
            ("MapEntry { key: ", key.clone()),
            (", value: ", value.clone()),
        ];
        for (number, (before, ty)) in parts.into_iter().enumerate() {
            self.write_known(before);
            self.add(I::LocalGet(0));
            if let Some((field, _)) = info.fields[number] {
                self.add_all([I::LocalGet(1), field_get(info.ty, field)]);
            }
            self.help(Helper::Write(ty));
        }
        self.write_known(" }");
    }

    /// For `Equal`: two maps are equal if they have the same keys with equal
    /// values, in any order.
    pub fn equal_maps(&mut self, ty: &Type) {
        let info = self.context.layout.map(ty);
        let value = parts(ty).1.clone();
        let (at, other) = (self.local(ValType::I32), self.local(ValType::I32));
        let differ = |code: &mut Self| {
            code.open(I::If(BlockType::Empty));
            code.add_all([I::I32Const(0), I::Return]);
            code.close();
        };
        self.add_all([I::LocalGet(0), field_get(info.ty, LENGTH)]);
        self.add_all([I::LocalGet(1), field_get(info.ty, LENGTH), I::I32Ne]);
        differ(self);
        self.walk(info, 0, at, |code| {
            code.add(I::LocalGet(1));
            code.key_at(info, 0, at);
            code.help(Helper::MapFind(ty.clone()));
            code.add_all([I::LocalTee(other), I::I32Const(0), I::I32LtS]);
            differ(code);
            code.value_at(info, 0, at);
            code.value_at(info, 1, other);
            code.equal(&value);
            code.add(I::I32Eqz);
            differ(code);
        });
    }

    /// For `Equal`: two entries.
    pub fn equal_entries(&mut self, ty: &Type) {
        let info = self.context.layout.entry(ty);
        let (key, value) = parts(ty);
        for (number, ty) in [key.clone(), value.clone()].into_iter().enumerate() {
            let Some((field, _)) = info.fields[number] else {
                continue;
            };
            self.add_all([I::LocalGet(0), field_get(info.ty, field)]);
            self.add_all([I::LocalGet(1), field_get(info.ty, field)]);
            self.equal(&ty);
            self.add(I::I32Eqz);
            self.open(I::If(BlockType::Empty));
            self.add_all([I::I32Const(0), I::Return]);
            self.close();
        }
    }
}

/// Copies items from one object of a row to another one of the same type.
fn copy(row: u32) -> I<'static> {
    I::ArrayCopy {
        array_type_index_dst: row,
        array_type_index_src: row,
    }
}
