//! The methods of String that cut a text into pieces or build a new one:
//! `split`, `lines`, `trim`, `replace`, `repeat`, `index_of`, `to_upper` and
//! `to_lower`.
//!
//! A character never starts in the middle of another one in UTF-8, so to find
//! one text in another it is enough to compare bytes.

use nawia_types::{Method, Type};
use wasm_encoder::{BlockType, Instruction as I, ValType};

use crate::array_methods::ArrayMethod;
use crate::function::Builder;
use crate::helpers::{Helper, Shape};
use crate::layout::reference;

/// The most bytes that a String can have.
const MAX_STRING: i64 = i32::MAX as i64;

impl Builder<'_, '_> {
    pub fn string_piece_shape(&mut self, helper: &Helper) -> Shape {
        let string = reference(self.context.layout.string);
        let (int, long) = (ValType::I32, ValType::I64);
        let strings = Type::Array(Box::new(Type::String));
        let strings = self.value_type(&strings);
        let position = Type::Option(Box::new(Type::Int));
        let (name, params, result) = match helper {
            Helper::Room => ("room in the memory", vec![long], None),
            Helper::Piece => ("a piece of a String", vec![string, int, int], Some(string)),
            Helper::Trim => ("String.trim", vec![string], Some(string)),
            Helper::Upper => ("String.to_upper", vec![string], Some(string)),
            Helper::Lower => ("String.to_lower", vec![string], Some(string)),
            Helper::IndexOf => {
                let result = self.value_type(&position);
                ("String.index_of", vec![string, string], result)
            }
            Helper::Repeat => ("String.repeat", vec![string, long, int], Some(string)),
            Helper::Split => ("String.split", vec![string, string], strings),
            Helper::Lines => ("String.lines", vec![string], strings),
            Helper::Replace => ("String.replace", vec![string; 3], Some(string)),
            _ => unreachable!("{helper:?} has nothing to do with Strings"),
        };
        Shape::new(name, params, result)
    }

    /// The code of the functions. The String is the first parameter.
    pub fn string_piece_body(&mut self, helper: &Helper) {
        let string = self.context.layout.string;
        let (int, long) = (ValType::I32, ValType::I64);
        let byte = I::ArrayGetU(string);
        let copy = I::ArrayCopy {
            array_type_index_dst: string,
            array_type_index_src: string,
        };
        let strings = Type::Array(Box::new(Type::String));
        match helper {
            // (bytes): makes the free memory at least this big. It grows in
            // pages of 64 KB.
            Helper::Room => {
                let (end, size) = (self.local(long), self.local(long));
                self.scratch_address();
                self.add_all([I::I64ExtendI32U, I::LocalGet(0), I::I64Add]);
                self.add_all([I::LocalTee(end), I::I64Const(u32::MAX.into()), I::I64GtU]);
                // More than a WebAssembly memory can ever hold.
                self.open(I::If(BlockType::Empty));
                self.add(I::Unreachable);
                self.close();
                self.add_all([I::MemorySize(0), I::I64ExtendI32U, I::I64Const(16)]);
                self.add_all([I::I64Shl, I::LocalSet(size)]);
                self.add_all([I::LocalGet(end), I::LocalGet(size), I::I64GtU]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(end), I::LocalGet(size), I::I64Sub]);
                self.add_all([I::I64Const(0xffff), I::I64Add, I::I64Const(16)]);
                self.add_all([I::I64ShrU, I::I32WrapI64, I::MemoryGrow(0)]);
                self.add_all([I::I32Const(-1), I::I32Eq]);
                // The engine has no more memory to give.
                self.open(I::If(BlockType::Empty));
                self.add(I::Unreachable);
                self.close();
                self.close();
            }
            // (string, from, to): the bytes from `from` up to `to`, which is
            // not included.
            Helper::Piece => {
                let out = self.local(reference(string));
                self.add_all([I::LocalGet(2), I::LocalGet(1), I::I32Sub]);
                self.add_all([I::ArrayNewDefault(string), I::LocalTee(out)]);
                self.add_all([I::I32Const(0), I::LocalGet(0), I::LocalGet(1)]);
                self.add_all([I::LocalGet(2), I::LocalGet(1), I::I32Sub, copy]);
                self.add(I::LocalGet(out));
            }
            // The runtime knows what white space is. It gets the text in the
            // memory and says where the rest starts and ends.
            Helper::Trim => {
                let length = self.local(int);
                let ends = self.local(long);
                self.add_all([I::LocalGet(0), I::I32Const(0)]);
                self.help(Helper::ToMemory);
                self.add(I::LocalSet(length));
                self.scratch_address();
                self.add_all([I::LocalGet(length), I::Call(self.context.runtime.trim_text)]);
                self.add_all([I::LocalSet(ends), I::LocalGet(0)]);
                self.add_all([
                    I::LocalGet(ends),
                    I::I64Const(32),
                    I::I64ShrU,
                    I::I32WrapI64,
                ]);
                self.add_all([I::LocalGet(ends), I::I32WrapI64]);
                self.help(Helper::Piece);
            }
            // The runtime has the tables of Unicode. It writes the new text
            // behind the old one, and that can be three times as long.
            Helper::Upper | Helper::Lower => {
                let full = self.context.runtime.full.expect("the big runtime");
                let (length, new_length) = (self.local(int), self.local(int));
                self.add_all([I::LocalGet(0), I::ArrayLen, I::I64ExtendI32U]);
                self.add_all([I::I64Const(4), I::I64Mul, I::I64Const(1), I::I64Add]);
                self.help(Helper::Room);
                self.add_all([I::LocalGet(0), I::I32Const(0)]);
                self.help(Helper::ToMemory);
                self.add(I::LocalSet(length));
                self.scratch_address();
                self.add(I::LocalGet(length));
                self.scratch_address();
                self.add_all([I::LocalGet(length), I::I32Add]);
                self.add(I::Call(match helper {
                    Helper::Upper => full.upper_text,
                    _ => full.lower_text,
                }));
                self.add(I::LocalSet(new_length));
                self.scratch_address();
                self.add_all([I::LocalGet(length), I::I32Add, I::LocalGet(new_length)]);
                self.help(Helper::FromMemory);
            }
            // (string, other): how many characters are before the first
            // place where `other` starts.
            Helper::IndexOf => {
                let position = Type::Option(Box::new(Type::Int));
                let (places, at, seen) = (self.local(int), self.local(int), self.local(int));
                let first = self.local(int);
                // An empty text is found right at the start.
                self.add_all([I::LocalGet(1), I::ArrayLen, I::I32Eqz]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::I32Const(0), I::I64Const(0)]);
                self.new_variant(0, &position);
                self.add(I::Return);
                self.close();
                self.add_all([I::LocalGet(1), I::I32Const(0), byte.clone()]);
                self.add(I::LocalSet(first));
                self.add_all([I::LocalGet(0), I::ArrayLen]);
                self.add_all([I::LocalGet(1), I::ArrayLen, I::I32Sub]);
                self.add_all([I::I32Const(1), I::I32Add, I::LocalTee(places)]);
                self.add_all([I::I32Const(0), I::I32GtS]);
                self.open(I::If(BlockType::Empty));
                self.count_up(at, places, |code| {
                    code.found_at(at, first);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::I32Const(0), I::LocalGet(seen), I::I64ExtendI32U]);
                    code.new_variant(0, &position);
                    code.add(I::Return);
                    code.close();
                    code.add(I::LocalGet(seen));
                    code.starts_character(at);
                    code.add_all([I::I32Add, I::LocalSet(seen)]);
                });
                self.close();
                self.add(I::I32Const(1));
                self.new_variant(1, &position);
            }
            // (string, times, message)
            Helper::Repeat => {
                let (length, times, index) = (self.local(int), self.local(int), self.local(int));
                let out = self.local(reference(string));
                self.add_all([I::LocalGet(1), I::I64Const(0), I::I64LeS]);
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalTee(length)]);
                self.add_all([I::I32Eqz, I::I32Or]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::I32Const(0), I::ArrayNewDefault(string), I::Return]);
                self.close();
                // First the number of times alone, so that the product below
                // fits into its 64 bits.
                self.add_all([I::LocalGet(1), I::I64Const(MAX_STRING), I::I64GtS]);
                self.add_all([I::LocalGet(1), I::LocalGet(length), I::I64ExtendI32U]);
                self.add_all([I::I64Mul, I::I64Const(MAX_STRING), I::I64GtS, I::I32Or]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(2), I::I64Const(0), I::I64Const(0)]);
                self.panic();
                self.close();
                self.add_all([I::LocalGet(1), I::I32WrapI64, I::LocalTee(times)]);
                self.add_all([I::LocalGet(length), I::I32Mul]);
                self.add_all([I::ArrayNewDefault(string), I::LocalSet(out)]);
                self.count_up(index, times, |code| {
                    code.add_all([I::LocalGet(out), I::LocalGet(index), I::LocalGet(length)]);
                    code.add_all([I::I32Mul, I::LocalGet(0), I::I32Const(0)]);
                    code.add_all([I::LocalGet(length), copy.clone()]);
                });
                self.add(I::LocalGet(out));
            }
            // (string, separator)
            Helper::Split => {
                let info = self.context.layout.array(&strings);
                let (width, limit, at) = (self.local(int), self.local(int), self.local(int));
                let (count, start, number) = (self.local(int), self.local(int), self.local(int));
                let first = self.local(int);
                let items = self.local(reference(info.backing));
                // Nothing is between all characters.
                self.add_all([I::LocalGet(1), I::ArrayLen, I::LocalTee(width), I::I32Eqz]);
                self.open(I::If(BlockType::Empty));
                self.add(I::LocalGet(0));
                self.help(Helper::Chars);
                self.add(I::Return);
                self.close();
                self.add_all([I::LocalGet(1), I::I32Const(0), byte.clone()]);
                self.add(I::LocalSet(first));
                // The last place where the separator can start.
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalGet(width)]);
                self.add_all([I::I32Sub, I::LocalSet(limit)]);
                // Walks over the text from left to right. Behind a separator
                // it goes on, so that two of them never share a byte.
                let walk = |code: &mut Self, found: &dyn Fn(&mut Self)| {
                    code.add_all([I::I32Const(0), I::LocalSet(at)]);
                    let exit = code.open(I::Block(BlockType::Empty));
                    let round = code.open(I::Loop(BlockType::Empty));
                    code.add_all([I::LocalGet(at), I::LocalGet(limit), I::I32GtS]);
                    code.add(I::BrIf(code.distance(exit)));
                    code.found_at(at, first);
                    code.open(I::If(BlockType::Empty));
                    found(code);
                    code.add_all([I::LocalGet(at), I::LocalGet(width), I::I32Add]);
                    code.add_all([I::LocalSet(at), I::Else]);
                    code.add_all([I::LocalGet(at), I::I32Const(1), I::I32Add]);
                    code.add(I::LocalSet(at));
                    code.close();
                    code.add(I::Br(code.distance(round)));
                    code.close();
                    code.close();
                };
                // First it counts the pieces, to know how big the array is.
                self.add_all([I::I32Const(1), I::LocalSet(count)]);
                walk(self, &|code| {
                    code.add_all([I::LocalGet(count), I::I32Const(1), I::I32Add]);
                    code.add(I::LocalSet(count));
                });
                self.add_all([I::LocalGet(count), I::ArrayNewDefault(info.backing)]);
                self.add(I::LocalSet(items));
                // The piece from `start` to the place on the stack.
                let keep = |code: &mut Self, end: I<'static>| {
                    code.add_all([I::LocalGet(items), I::LocalGet(number)]);
                    code.add_all([I::LocalGet(0), I::LocalGet(start), end]);
                    code.help(Helper::Piece);
                    code.add(I::ArraySet(info.backing));
                };
                walk(self, &|code| {
                    keep(code, I::LocalGet(at));
                    code.add_all([I::LocalGet(number), I::I32Const(1), I::I32Add]);
                    code.add(I::LocalSet(number));
                    code.add_all([I::LocalGet(at), I::LocalGet(width), I::I32Add]);
                    code.add(I::LocalSet(start));
                });
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalSet(at)]);
                keep(self, I::LocalGet(at));
                self.add_all([I::I32Const(0), I::LocalGet(count), I::LocalGet(items)]);
                self.add(I::StructNew(info.ty));
            }
            Helper::Lines => {
                const NEWLINE: i32 = b'\n' as i32;
                const RETURN: i32 = b'\r' as i32;
                let info = self.context.layout.array(&strings);
                let (length, index, count) = (self.local(int), self.local(int), self.local(int));
                let (start, end, number) = (self.local(int), self.local(int), self.local(int));
                let items = self.local(reference(info.backing));
                // Puts 1 on the stack if the byte at the place on the stack
                // is this one.
                let is = |code: &mut Self, wanted: i32| {
                    code.add_all([byte.clone(), I::I32Const(wanted), I::I32Eq]);
                };
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalSet(length)]);
                // Every newline ends a line.
                self.count_up(index, length, |code| {
                    code.add_all([I::LocalGet(count), I::LocalGet(0), I::LocalGet(index)]);
                    is(code, NEWLINE);
                    code.add_all([I::I32Add, I::LocalSet(count)]);
                });
                // So does the end of the text, if something is left there.
                self.add(I::LocalGet(length));
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(count), I::LocalGet(0)]);
                self.add_all([I::LocalGet(length), I::I32Const(1), I::I32Sub]);
                self.add_all([byte.clone(), I::I32Const(NEWLINE), I::I32Ne]);
                self.add_all([I::I32Add, I::LocalSet(count)]);
                self.close();
                self.add_all([I::LocalGet(count), I::ArrayNewDefault(info.backing)]);
                self.add(I::LocalSet(items));
                let keep = |code: &mut Self, end: u32| {
                    code.add_all([I::LocalGet(items), I::LocalGet(number)]);
                    code.add_all([I::LocalGet(0), I::LocalGet(start), I::LocalGet(end)]);
                    code.help(Helper::Piece);
                    code.add(I::ArraySet(info.backing));
                };
                self.count_up(index, length, |code| {
                    code.add_all([I::LocalGet(0), I::LocalGet(index)]);
                    is(code, NEWLINE);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::LocalGet(index), I::LocalSet(end)]);
                    // A carriage return right before the newline goes away
                    // with it.
                    code.add_all([I::LocalGet(end), I::LocalGet(start), I::I32GtU]);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::LocalGet(0), I::LocalGet(end), I::I32Const(1)]);
                    code.add(I::I32Sub);
                    is(code, RETURN);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::LocalGet(end), I::I32Const(1), I::I32Sub]);
                    code.add(I::LocalSet(end));
                    code.close();
                    code.close();
                    keep(code, end);
                    code.add_all([I::LocalGet(number), I::I32Const(1), I::I32Add]);
                    code.add(I::LocalSet(number));
                    code.add_all([I::LocalGet(index), I::I32Const(1), I::I32Add]);
                    code.add(I::LocalSet(start));
                    code.close();
                });
                self.add_all([I::LocalGet(start), I::LocalGet(length), I::I32LtU]);
                self.open(I::If(BlockType::Empty));
                keep(self, length);
                self.close();
                self.add_all([I::I32Const(0), I::LocalGet(count), I::LocalGet(items)]);
                self.add(I::StructNew(info.ty));
            }
            // (string, old, new): the pieces between the old text, joined
            // with the new one.
            Helper::Replace => {
                self.add_all([I::LocalGet(1), I::ArrayLen, I::I32Eqz]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(0), I::Return]);
                self.close();
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::Split);
                self.add(I::LocalGet(2));
                self.help(Helper::ArrayMethod(ArrayMethod {
                    method: Method::ArrayJoin,
                    array: strings,
                    args: vec![Type::String],
                    result: Type::String,
                }));
            }
            _ => unreachable!("{helper:?} has nothing to do with Strings"),
        }
    }
}
