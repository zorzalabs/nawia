//! Changing variables and parts of them, as in `grid[y][x] = true`.
//!
//! Before a part changes, every array and struct on the way from the variable
//! to that part has to be one that nobody else holds. If one has the flag, a
//! copy takes its place. See "Values with copy on write" in the design.

use nawia_diagnostics::Span;
use nawia_interp::panics::{self, Length};
use nawia_types::tree::{BinaryOp, Expr, Place, Step, StepKind};
use nawia_types::{Method, Type};
use wasm_encoder::{Instruction as I, ValType};

use crate::function::{Builder, Flow, Use, field_get, field_set};
use crate::helpers::Helper;
use crate::layout::ITEMS;

impl Builder<'_, '_> {
    /// `place = value` and `place += value`. `span` is all of it.
    pub fn assign(
        &mut self,
        place: &Place,
        op: Option<BinaryOp>,
        value: &Expr,
        span: Span,
    ) -> Flow {
        let Some((last, _)) = place.steps.split_last() else {
            self.before_write(place.local);
            match op {
                None => self.expr(value)?,
                Some(op) => {
                    // The old value waits on the stack.
                    self.read(place.local);
                    self.expr(value)?;
                    self.operator(op, &place.ty, value, span);
                }
            }
            self.write(place.local);
            return Flow::Continue(());
        };
        // First the indexes, then the value, then the write with its checks.
        let indexes = self.indexes(place)?;
        match op {
            None => self.expr(value)?,
            Some(op) => {
                self.read_place(place, &indexes);
                self.expr(value)?;
                self.operator(op, &place.ty, value, span);
            }
        }
        let held = self.hold(&place.ty);
        let (container, ty) = self.own_path(place, &indexes, place.steps.len() - 1);
        // `map[key] = value` adds the key if it is new. Anything else needs
        // the key to be there already.
        let adds = op.is_none();
        self.store(last, container, &ty, indexes.last().copied(), held, adds);
        self.release(&ty, container);
        self.release_all(held, place, indexes);
        Flow::Continue(())
    }

    /// Takes the value on the stack into a variable, if its type has one.
    fn hold(&mut self, ty: &Type) -> Option<(ValType, u32)> {
        let ty = self.value_type(ty)?;
        let temp = self.temp(ty);
        self.add(I::LocalSet(temp));
        Some((ty, temp))
    }

    fn release(&mut self, ty: &Type, temp: u32) {
        let ty = self.value_type(ty).expect("it has a variable");
        self.free(ty, temp);
    }

    fn release_all(&mut self, held: Option<(ValType, u32)>, place: &Place, indexes: Vec<u32>) {
        if let Some((ty, temp)) = held {
            self.free(ty, temp);
        }
        let types: Vec<Type> = (place.steps.iter())
            .filter_map(|step| match &step.kind {
                StepKind::Index(index) | StepKind::Key(index) => Some(index.ty.clone()),
                StepKind::Field(_) => None,
            })
            .collect();
        for (index, ty) in indexes.into_iter().zip(types) {
            let ty = self
                .value_type(&ty)
                .expect("positions and keys have a place");
            self.free(ty, index);
        }
    }

    /// Works out the positions and keys in the `[ ]` of a place, into
    /// variables.
    fn indexes(&mut self, place: &Place) -> ControlFlowOf<Vec<u32>> {
        let mut indexes = Vec::new();
        for step in &place.steps {
            if let StepKind::Index(index) | StepKind::Key(index) = &step.kind {
                self.expr(index)?;
                let ty = self
                    .value_type(&index.ty)
                    .expect("positions and keys have a place");
                let temp = self.temp(ty);
                self.add(I::LocalSet(temp));
                indexes.push(temp);
            }
        }
        ControlFlowOf::Continue(indexes)
    }

    /// Puts the value of a place on the stack. Nothing is copied for this.
    fn read_place(&mut self, place: &Place, indexes: &[u32]) {
        let mut indexes = indexes.iter();
        let mut ty = self.local_type(place.local);
        self.read(place.local);
        for step in &place.steps {
            match &step.kind {
                StepKind::Field(index) => {
                    let Type::Struct(id) = ty else {
                        unreachable!("only structs have fields");
                    };
                    let info = self.context.layout.structure(id);
                    match info.fields[*index] {
                        Some((field, _)) => self.add(field_get(info.ty, field)),
                        None => self.add(I::Drop),
                    }
                }
                StepKind::Index(_) => {
                    let index = *indexes.next().expect("there is one for each `[ ]`");
                    let table = self.no_item(step.span, false);
                    self.add_all([I::LocalGet(index), I::I32Const(table)]);
                    self.help(Helper::Item(ty));
                }
                StepKind::Key(_) => {
                    let key = *indexes.next().expect("there is one for each `[ ]`");
                    let table = self.no_key(step.span);
                    self.add_all([I::LocalGet(key), I::I32Const(table)]);
                    self.help(Helper::MapValueAt(ty));
                }
            }
            ty = step.ty.clone();
        }
    }

    /// Makes sure that nobody else holds the variable's value, or what the
    /// first `count` steps lead to. Gives back a variable with the last of
    /// these values, and its type.
    fn own_path(&mut self, place: &Place, indexes: &[u32], count: usize) -> (u32, Type) {
        let mut indexes = indexes.iter();
        let mut ty = self.local_type(place.local);
        let mut value = self
            .value_type(&ty)
            .expect("it has parts, so it is an object");
        let mut held = self.temp(value);
        self.before_write(place.local);
        self.read(place.local);
        self.help(Helper::Unique(ty.clone()));
        self.add(I::LocalTee(held));
        self.write(place.local);
        for step in &place.steps[..count] {
            let inside = self.value_type(&step.ty).expect("it has parts too");
            let next = self.temp(inside);
            match &step.kind {
                StepKind::Field(index) => {
                    let Type::Struct(id) = ty else {
                        unreachable!("only structs have fields");
                    };
                    let info = self.context.layout.structure(id);
                    let (field, _) = info.fields[*index].expect("an object needs a place");
                    self.add_all([I::LocalGet(held), I::LocalGet(held)]);
                    self.add(field_get(info.ty, field));
                    self.help(Helper::Unique(step.ty.clone()));
                    self.add_all([I::LocalTee(next), field_set(info.ty, field)]);
                }
                StepKind::Index(_) => {
                    let info = self.context.layout.array(&ty);
                    let index = *indexes.next().expect("there is one for each `[ ]`");
                    let at = self.position(step, held, index);
                    let item = [
                        I::LocalGet(held),
                        field_get(info.ty, ITEMS),
                        I::LocalGet(at),
                    ];
                    self.add_all(item.clone());
                    self.add_all(item);
                    self.add(I::ArrayGet(info.backing));
                    self.help(Helper::Unique(step.ty.clone()));
                    self.add_all([I::LocalTee(next), I::ArraySet(info.backing)]);
                    self.free(ValType::I32, at);
                }
                StepKind::Key(_) => {
                    let info = self.context.layout.map(&ty);
                    let key = *indexes.next().expect("there is one for each `[ ]`");
                    let at = self.key_position(step, &ty, held, key, false);
                    let value = [
                        I::LocalGet(held),
                        field_get(info.ty, crate::maps::VALUES),
                        I::LocalGet(at),
                    ];
                    self.add_all(value.clone());
                    self.add_all(value);
                    self.add(I::ArrayGet(info.values.backing));
                    self.help(Helper::Unique(step.ty.clone()));
                    self.add_all([I::LocalTee(next), I::ArraySet(info.values.backing)]);
                    self.free(ValType::I32, at);
                }
            }
            self.free(value, held);
            (held, value, ty) = (next, inside, step.ty.clone());
        }
        (held, ty)
    }

    /// Checks the index of a step into the array in the variable `array`.
    /// Gives back a variable with the position.
    fn position(&mut self, step: &Step, array: u32, index: u32) -> u32 {
        let at = self.temp(ValType::I32);
        let table = self.no_item(step.span, false);
        self.add_all([I::LocalGet(array), I::LocalGet(index), I::I32Const(table)]);
        self.help(Helper::Position);
        self.add(I::LocalSet(at));
        at
    }

    /// The last step of a write: puts the value in `held` into a part of the
    /// array or struct in the variable `container`.
    fn store(
        &mut self,
        step: &Step,
        container: u32,
        ty: &Type,
        index: Option<u32>,
        held: Option<(ValType, u32)>,
        adds: bool,
    ) {
        match &step.kind {
            StepKind::Field(field) => {
                let Type::Struct(id) = ty else {
                    unreachable!("only structs have fields");
                };
                let info = self.context.layout.structure(*id);
                if let (Some((field, _)), Some((_, value))) = (info.fields[*field], held) {
                    self.add_all([I::LocalGet(container), I::LocalGet(value)]);
                    self.add(field_set(info.ty, field));
                }
            }
            StepKind::Index(_) => {
                let info = self.context.layout.array(ty);
                let index = index.expect("there is one for each `[ ]`");
                let at = self.position(step, container, index);
                self.add_all([I::LocalGet(container), field_get(info.ty, ITEMS)]);
                self.add(I::LocalGet(at));
                if let Some((_, value)) = held {
                    self.add(I::LocalGet(value));
                }
                self.item_set(info);
                self.free(ValType::I32, at);
            }
            StepKind::Key(_) => {
                let info = self.context.layout.map(ty);
                let key = index.expect("there is one for each `[ ]`");
                let at = self.key_position(step, ty, container, key, adds);
                self.add_all([
                    I::LocalGet(container),
                    field_get(info.ty, crate::maps::VALUES),
                ]);
                self.add(I::LocalGet(at));
                if let Some((_, value)) = held {
                    self.add(I::LocalGet(value));
                }
                self.item_set(info.values);
                self.free(ValType::I32, at);
            }
        }
    }

    /// Finds the key in the variable `key` in the map in the variable `map`.
    /// Gives back a variable with its position. If the map doesn't have the
    /// key, it is added with `adds`, and otherwise the program stops.
    fn key_position(&mut self, step: &Step, ty: &Type, map: u32, key: u32, adds: bool) -> u32 {
        let at = self.temp(ValType::I32);
        self.add_all([I::LocalGet(map), I::LocalGet(key)]);
        if adds {
            self.help(Helper::MapAdd(ty.clone()));
        } else {
            let table = self.no_key(step.span);
            self.add(I::I32Const(table));
            self.help(Helper::MapAt(ty.clone()));
        }
        self.add(I::LocalSet(at));
        at
    }

    /// Calls a method that changes an array or a map in its place, such as
    /// `push`.
    /// `span` is the whole call.
    pub fn change_in_place(
        &mut self,
        method: Method,
        place: &Place,
        args: &[Expr],
        span: Span,
    ) -> Flow {
        let indexes = self.indexes(place)?;
        let mut held = Vec::new();
        for arg in args {
            self.expr(arg)?;
            held.push(self.hold(&arg.ty));
        }
        if matches!(method, Method::ArrayClear | Method::MapClear) {
            // Others may still hold the old items, but there is no need to
            // copy them first: the place just gets a new array.
            match place.steps.split_last() {
                None => {
                    self.before_write(place.local);
                    self.empty_of(&place.ty);
                    self.write(place.local);
                }
                Some((last, _)) => {
                    self.empty_of(&place.ty);
                    let empty = self.hold(&place.ty);
                    let (container, ty) = self.own_path(place, &indexes, place.steps.len() - 1);
                    let index = indexes.last().copied();
                    self.store(last, container, &ty, index, empty, false);
                    self.release(&ty, container);
                    if let Some((ty, temp)) = empty {
                        self.free(ty, temp);
                    }
                }
            }
            self.release_all(None, place, indexes);
            return Flow::Continue(());
        }
        let (array, ty) = self.own_path(place, &indexes, place.steps.len());
        self.add(I::LocalGet(array));
        for (_, arg) in held.iter().flatten() {
            self.add(I::LocalGet(*arg));
        }
        let marks = self.context.messages.marks;
        let many = Length::Many {
            length: marks.third,
            last: marks.last,
        };
        match method {
            Method::ArrayPush => self.help(Helper::Push(ty.clone())),
            Method::ArrayPop => self.help(Helper::Pop(ty.clone())),
            Method::ArrayInsert => {
                let messages = [Length::Zero, Length::One, many].map(|length| {
                    let panic = panics::no_place(marks.first, &length, span);
                    self.context.messages.add(&panic)
                });
                let table = self.context.messages.table(&messages);
                self.add(I::I32Const(table));
                self.help(Helper::Insert(ty.clone()));
            }
            Method::ArrayRemove => {
                let table = self.no_item(span, false);
                self.add(I::I32Const(table));
                self.help(Helper::Remove(ty.clone()));
            }
            Method::MapRemove => self.help(Helper::MapRemove(ty.clone())),
            _ => unreachable!("`{}` doesn't change an array", method.name()),
        }
        self.release(&ty, array);
        for (ty, arg) in held.into_iter().flatten() {
            self.free(ty, arg);
        }
        self.release_all(None, place, indexes);
        Flow::Continue(())
    }

    /// An empty array or map of this type.
    fn empty_of(&mut self, ty: &Type) {
        match ty {
            Type::Map(..) => self.empty_map(ty),
            _ => self.empty_array(ty),
        }
    }

    /// For methods that only need what all arrays have in common.
    pub fn array_length(&mut self, receiver: &Expr) -> Flow {
        self.eval(receiver, Use::Peek)?;
        let any = self.context.layout.any_array;
        self.add(field_get(any, crate::layout::LENGTH));
        Flow::Continue(())
    }
}

/// Like [`Flow`], with a value if the code goes on.
type ControlFlowOf<T> = std::ops::ControlFlow<(), T>;
