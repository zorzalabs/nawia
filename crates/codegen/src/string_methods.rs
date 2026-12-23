//! The methods of String.
//!
//! A String is bytes in UTF-8, where a character takes one to four bytes. The
//! methods count in characters, so most of them have to walk over the bytes.
//! The first byte of a character says how many follow, and the bytes that
//! follow all look like `10xxxxxx`.

use nawia_diagnostics::Span;
use nawia_interp::panics::{self, Length};
use nawia_types::tree::Expr;
use nawia_types::{Method, Type};
use wasm_encoder::{BlockType, Instruction as I, ValType};

use crate::function::{Builder, Flow, Use};
use crate::helpers::Helper;
use crate::layout::reference;

impl Builder<'_, '_> {
    /// The three messages for a `slice` that doesn't fit: for something with
    /// no items, with one, and with more. `what` says how long it is.
    pub fn no_slice(&mut self, span: Span, what: impl Fn(&Length<char>) -> String) -> i32 {
        let marks = self.context.messages.marks;
        let many = Length::Many {
            length: marks.third,
            last: marks.last,
        };
        let messages = [Length::Zero, Length::One, many].map(|length| {
            let what = what(&length);
            let panic = panics::no_slice(marks.first, marks.second, &length, what, span);
            self.context.messages.add(&panic)
        });
        self.context.messages.table(&messages)
    }

    /// Calls a method of a String. `span` is the whole call.
    pub fn string_method(
        &mut self,
        method: Method,
        receiver: &Expr,
        args: &[Expr],
        span: Span,
    ) -> Flow {
        // A String never changes, so the arguments can't get in its way.
        self.eval(receiver, Use::Peek)?;
        for arg in args {
            self.eval(arg, Use::Peek)?;
        }
        match method {
            Method::StringLength => {
                self.help(Helper::StringLength);
                self.add(I::I64ExtendI32U);
            }
            Method::StringIsEmpty => self.add_all([I::ArrayLen, I::I32Eqz]),
            Method::StringChars => self.help(Helper::Chars),
            Method::StringSlice => {
                let table = self.no_slice(span, panics::characters);
                self.add(I::I32Const(table));
                self.help(Helper::StringSlice);
            }
            Method::StringContains => self.help(Helper::Contains),
            Method::StringStartsWith => {
                self.add(I::I32Const(0));
                self.help(Helper::MatchesAt);
            }
            Method::StringEndsWith => self.help(Helper::EndsWith),
            Method::StringParseInt => self.help(Helper::ParseInt),
            Method::StringParseFloat => self.help(Helper::ParseFloat),
            Method::StringCodePoint => {
                self.message(&panics::no_character(span));
                self.help(Helper::CodePoint);
            }
            Method::StringIndexOf => self.help(Helper::IndexOf),
            Method::StringSplit => self.help(Helper::Split),
            Method::StringLines => self.help(Helper::Lines),
            Method::StringTrim => self.help(Helper::Trim),
            Method::StringReplace => self.help(Helper::Replace),
            Method::StringRepeat => {
                self.message(&panics::too_long(span));
                self.help(Helper::Repeat);
            }
            Method::StringToUpper => self.help(Helper::Upper),
            Method::StringToLower => self.help(Helper::Lower),
            _ => unreachable!("`{}` is no method of String", method.name()),
        }
        Flow::Continue(())
    }

    /// Puts 1 on the stack if the byte at the position `index` of the String
    /// in the first parameter starts a character, and 0 if it is in the
    /// middle of one.
    pub fn starts_character(&mut self, index: u32) {
        let string = self.context.layout.string;
        self.add_all([I::LocalGet(0), I::LocalGet(index), I::ArrayGetU(string)]);
        self.add_all([I::I32Const(0xc0), I::I32And, I::I32Const(0x80), I::I32Ne]);
    }

    /// The code of the functions for the methods. The String is the first
    /// parameter.
    pub fn string_method_body(&mut self, helper: &Helper) {
        let string = self.context.layout.string;
        let int = ValType::I32;
        let byte = I::ArrayGetU(string);
        let copy = I::ArrayCopy {
            array_type_index_dst: string,
            array_type_index_src: string,
        };
        let give = |code: &mut Self, value: i32| {
            code.open(I::If(BlockType::Empty));
            code.add_all([I::I32Const(value), I::Return]);
            code.close();
        };
        match helper {
            // How many characters there are.
            Helper::StringLength => {
                let (length, index, count) = (self.local(int), self.local(int), self.local(int));
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalSet(length)]);
                self.count_up(index, length, |code| {
                    code.add(I::LocalGet(count));
                    code.starts_character(index);
                    code.add_all([I::I32Add, I::LocalSet(count)]);
                });
                self.add(I::LocalGet(count));
            }
            // (string, number): the position of the byte where the character
            // with this number starts. The number of all characters gives
            // the end.
            Helper::Offset => {
                let (length, index, seen) = (self.local(int), self.local(int), self.local(int));
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalSet(length)]);
                self.count_up(index, length, |code| {
                    code.starts_character(index);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::LocalGet(seen), I::LocalGet(1), I::I32Eq]);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::LocalGet(index), I::Return]);
                    code.close();
                    code.add_all([I::LocalGet(seen), I::I32Const(1), I::I32Add]);
                    code.add(I::LocalSet(seen));
                    code.close();
                });
                self.add(I::LocalGet(length));
            }
            // (string, from, to, messages)
            Helper::StringSlice => {
                let (count, start, size) = (self.local(int), self.local(int), self.local(int));
                let out = self.local(reference(string));
                self.add(I::LocalGet(0));
                self.help(Helper::StringLength);
                self.add(I::LocalSet(count));
                self.slice_check(count);
                self.add_all([I::LocalGet(0), I::LocalGet(1), I::I32WrapI64]);
                self.help(Helper::Offset);
                self.add(I::LocalSet(start));
                self.add_all([I::LocalGet(0), I::LocalGet(2), I::I32WrapI64]);
                self.help(Helper::Offset);
                self.add_all([I::LocalGet(start), I::I32Sub, I::LocalTee(size)]);
                self.add_all([I::ArrayNewDefault(string), I::LocalTee(out)]);
                self.add_all([I::I32Const(0), I::LocalGet(0), I::LocalGet(start)]);
                self.add_all([I::LocalGet(size), copy, I::LocalGet(out)]);
            }
            // (string, other, at): whether the bytes of `other` are in the
            // String at this position.
            Helper::MatchesAt => {
                let (length, index) = (self.local(int), self.local(int));
                self.add_all([I::LocalGet(2), I::I32Const(0), I::I32LtS]);
                give(self, 0);
                self.add_all([I::LocalGet(1), I::ArrayLen, I::LocalTee(length)]);
                self.add_all([I::LocalGet(2), I::I32Add]);
                self.add_all([I::LocalGet(0), I::ArrayLen, I::I32GtU]);
                give(self, 0);
                self.count_up(index, length, |code| {
                    code.add_all([I::LocalGet(0), I::LocalGet(2), I::LocalGet(index)]);
                    code.add_all([I::I32Add, byte.clone()]);
                    code.add_all([I::LocalGet(1), I::LocalGet(index), byte.clone()]);
                    code.add(I::I32Ne);
                    give(code, 0);
                });
                self.add(I::I32Const(1));
            }
            // (string, other, from): the position of the first byte at or
            // behind `from` where `other` starts, or -1. A character never
            // starts in the middle of another one, so it is enough to
            // compare bytes.
            //
            // Looking at every place in turn is slow for a long text. So
            // this looks at the byte under the end of `other` first. If it
            // is the wrong one, and the byte behind it is in `other`
            // nowhere at all, then nothing can start before that byte, and
            // the search jumps over all of it. Which bytes are in `other` is
            // kept as 64 bits: a byte sets the bit of its lowest six bits.
            // Two bytes can share a bit, which only makes a jump shorter.
            Helper::Find => {
                let long = ValType::I64;
                let (width, last_place, end) = (self.local(int), self.local(int), self.local(int));
                let (last, shift, index) = (self.local(int), self.local(int), self.local(int));
                let here = self.local(int);
                let bit = self.local(long);
                let at = 2;
                // Nothing is found right where the search starts.
                self.add_all([I::LocalGet(1), I::ArrayLen, I::LocalTee(width), I::I32Eqz]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(at), I::Return]);
                self.close();
                // The last place where `other` can start.
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalGet(width)]);
                self.add_all([I::I32Sub, I::LocalTee(last_place)]);
                self.add_all([I::LocalGet(at), I::I32LtS]);
                give(self, -1);
                self.add_all([I::LocalGet(width), I::I32Const(1), I::I32Sub]);
                self.add(I::LocalSet(end));
                self.add_all([I::LocalGet(1), I::LocalGet(end), byte.clone()]);
                self.add(I::LocalSet(last));
                // One byte: there is nothing to jump over.
                self.add_all([I::LocalGet(end), I::I32Eqz]);
                self.open(I::If(BlockType::Empty));
                let round = self.open(I::Loop(BlockType::Empty));
                self.add_all([I::LocalGet(0), I::LocalGet(at), byte.clone()]);
                self.add_all([I::LocalGet(last), I::I32Eq]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(at), I::Return]);
                self.close();
                self.add_all([I::LocalGet(at), I::I32Const(1), I::I32Add]);
                self.add_all([I::LocalTee(at), I::LocalGet(last_place), I::I32LeS]);
                self.add(I::BrIf(self.distance(round)));
                self.close();
                self.add_all([I::I32Const(-1), I::Return]);
                self.close();
                // Sets the bit of the byte on the stack.
                let note = |code: &mut Self| {
                    code.add_all([I::I32Const(63), I::I32And, I::I64ExtendI32U]);
                    code.add(I::LocalSet(bit));
                    code.add_all([I::I64Const(1), I::LocalGet(bit), I::I64Shl]);
                };
                // Which bytes `other` has, and how far the search can go on
                // when only its last byte fits: up to where that byte comes
                // before in `other`.
                let bits = self.local(long);
                self.add_all([I::LocalGet(end), I::LocalSet(shift)]);
                self.count_up(index, end, |code| {
                    code.add_all([I::LocalGet(1), I::LocalGet(index), byte.clone()]);
                    code.add(I::LocalTee(here));
                    note(code);
                    code.add_all([I::LocalGet(bits), I::I64Or, I::LocalSet(bits)]);
                    code.add_all([I::LocalGet(here), I::LocalGet(last), I::I32Eq]);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::LocalGet(end), I::LocalGet(index), I::I32Sub]);
                    code.add_all([I::I32Const(1), I::I32Sub, I::LocalSet(shift)]);
                    code.close();
                });
                self.add(I::LocalGet(last));
                note(self);
                self.add_all([I::LocalGet(bits), I::I64Or, I::LocalSet(bits)]);
                // Leaves if this was the last place. If not, there is a byte
                // behind the place where `other` would end, and 1 goes on the
                // stack if `other` doesn't have it.
                let exit = self.open(I::Block(BlockType::Empty));
                let round = self.open(I::Loop(BlockType::Empty));
                let foreign = |code: &mut Self| {
                    code.add_all([I::LocalGet(at), I::LocalGet(last_place), I::I32GeS]);
                    code.add(I::BrIf(code.distance(exit)));
                    code.add_all([I::LocalGet(bits), I::LocalGet(0), I::LocalGet(at)]);
                    code.add_all([I::LocalGet(width), I::I32Add, byte.clone()]);
                    code.add_all([I::I32Const(63), I::I32And, I::I64ExtendI32U]);
                    code.add_all([I::I64ShrU, I::I64Const(1), I::I64And, I::I64Eqz]);
                };
                let jump = |code: &mut Self, by: u32| {
                    code.add_all([I::LocalGet(at), I::LocalGet(by), I::I32Add]);
                    code.add(I::LocalSet(at));
                };
                self.add_all([I::LocalGet(0), I::LocalGet(at), I::LocalGet(end)]);
                self.add_all([I::I32Add, byte.clone(), I::LocalGet(last), I::I32Eq]);
                self.open(I::If(BlockType::Empty));
                // The last byte fits. Do the others?
                self.add_all([I::I32Const(0), I::LocalSet(index)]);
                let wrong = self.open(I::Block(BlockType::Empty));
                let next = self.open(I::Loop(BlockType::Empty));
                self.add_all([I::LocalGet(index), I::LocalGet(end), I::I32GeU]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(at), I::Return]);
                self.close();
                self.add_all([I::LocalGet(0), I::LocalGet(at), I::LocalGet(index)]);
                self.add_all([I::I32Add, byte.clone()]);
                self.add_all([I::LocalGet(1), I::LocalGet(index), byte.clone()]);
                self.add_all([I::I32Ne, I::BrIf(self.distance(wrong))]);
                self.add_all([I::LocalGet(index), I::I32Const(1), I::I32Add]);
                self.add_all([I::LocalSet(index), I::Br(self.distance(next))]);
                self.close();
                self.close();
                foreign(self);
                self.open(I::If(BlockType::Empty));
                jump(self, width);
                self.add(I::Else);
                jump(self, shift);
                self.close();
                self.add(I::Else);
                foreign(self);
                self.open(I::If(BlockType::Empty));
                jump(self, width);
                self.close();
                self.close();
                self.add_all([I::LocalGet(at), I::I32Const(1), I::I32Add]);
                self.add_all([I::LocalTee(at), I::LocalGet(last_place), I::I32LeS]);
                self.add(I::BrIf(self.distance(round)));
                self.close();
                self.close();
                self.add(I::I32Const(-1));
            }
            Helper::Contains => {
                self.add_all([I::LocalGet(0), I::LocalGet(1), I::I32Const(0)]);
                self.help(Helper::Find);
                self.add_all([I::I32Const(0), I::I32GeS]);
            }
            Helper::EndsWith => {
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.add_all([I::LocalGet(0), I::ArrayLen]);
                self.add_all([I::LocalGet(1), I::ArrayLen, I::I32Sub]);
                self.help(Helper::MatchesAt);
            }
            Helper::Chars => {
                let ty = Type::Array(Box::new(Type::String));
                let info = self.context.layout.array(&ty);
                let (count, index, at) = (self.local(int), self.local(int), self.local(int));
                let (width, first) = (self.local(int), self.local(int));
                let items = self.local(reference(info.backing));
                let piece = self.local(reference(string));
                self.add(I::LocalGet(0));
                self.help(Helper::StringLength);
                self.add(I::LocalTee(count));
                self.add_all([I::ArrayNewDefault(info.backing), I::LocalSet(items)]);
                self.count_up(index, count, |code| {
                    code.add_all([I::LocalGet(0), I::LocalGet(at), byte.clone()]);
                    code.add(I::LocalSet(first));
                    // 0xxxxxxx is alone, 110xxxxx starts two bytes, 1110xxxx
                    // three and 11110xxx four.
                    code.add(I::I32Const(1));
                    for limit in [0xc0, 0xe0, 0xf0] {
                        code.add_all([I::LocalGet(first), I::I32Const(limit), I::I32GeU]);
                        code.add(I::I32Add);
                    }
                    code.add(I::LocalTee(width));
                    code.add_all([I::ArrayNewDefault(string), I::LocalTee(piece)]);
                    code.add_all([I::I32Const(0), I::LocalGet(0), I::LocalGet(at)]);
                    code.add_all([I::LocalGet(width), copy.clone()]);
                    code.add_all([I::LocalGet(items), I::LocalGet(index)]);
                    code.add_all([I::LocalGet(piece), I::ArraySet(info.backing)]);
                    code.add_all([I::LocalGet(at), I::LocalGet(width), I::I32Add]);
                    code.add(I::LocalSet(at));
                });
                self.add_all([I::I32Const(0), I::LocalGet(count), I::LocalGet(items)]);
                self.add(I::StructNew(info.ty));
            }
            // The runtime reads numbers. It gets the text in the memory.
            Helper::ParseInt | Helper::ParseFloat => {
                let length = self.local(int);
                self.add_all([I::LocalGet(0), I::I32Const(0)]);
                self.help(Helper::ToMemory);
                self.add(I::LocalSet(length));
                let runtime = &self.context.runtime;
                let (is_int, parse_int) = (runtime.is_int, runtime.parse_int);
                let parse_float = runtime.full.map(|full| full.parse_float);
                let inside = match helper {
                    Helper::ParseInt => Type::Int,
                    _ => Type::Float,
                };
                let option = Type::Option(Box::new(inside));
                let result = self.block_type(&option);
                if let Helper::ParseInt = helper {
                    self.scratch_address();
                    self.add_all([I::LocalGet(length), I::Call(is_int)]);
                    self.open(I::If(result));
                    self.add(I::I32Const(0));
                    self.scratch_address();
                    self.add_all([I::LocalGet(length), I::Call(parse_int)]);
                } else {
                    let number = self.local(ValType::F64);
                    let parse = parse_float.expect("the runtime for programs that read Floats");
                    self.scratch_address();
                    self.add_all([I::LocalGet(length), I::Call(parse)]);
                    // Only NaN is not equal to itself, and it stands for
                    // "this is no number".
                    self.add_all([I::LocalTee(number), I::LocalGet(number), I::F64Eq]);
                    self.open(I::If(result));
                    self.add_all([I::I32Const(0), I::LocalGet(number)]);
                }
                self.new_variant(0, &option);
                self.add_all([I::Else, I::I32Const(1)]);
                self.new_variant(1, &option);
                self.close();
            }
            // (string, message): the number of the first character.
            Helper::CodePoint => {
                let first = self.local(int);
                // The bits of one of the bytes that follow, moved to their
                // place in the number.
                let more = |code: &mut Self, index: i32, shift: i32| {
                    code.add_all([I::LocalGet(0), I::I32Const(index), byte.clone()]);
                    code.add_all([I::I32Const(0x3f), I::I32And]);
                    code.add_all([I::I32Const(shift), I::I32Shl, I::I32Or]);
                };
                self.add_all([I::LocalGet(0), I::ArrayLen, I::I32Eqz]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(1), I::I64Const(0), I::I64Const(0)]);
                self.panic();
                self.close();
                self.add_all([I::LocalGet(0), I::I32Const(0), byte.clone()]);
                self.add(I::LocalSet(first));
                // How many bytes follow, and which bits of the first byte
                // belong to the number.
                for (limit, bits, following) in [(0x80, 0x7f, 0), (0xe0, 0x1f, 1), (0xf0, 0x0f, 2)]
                {
                    self.add_all([I::LocalGet(first), I::I32Const(limit), I::I32LtU]);
                    self.open(I::If(BlockType::Empty));
                    self.add_all([I::LocalGet(first), I::I32Const(bits), I::I32And]);
                    self.add_all([I::I32Const(6 * following), I::I32Shl]);
                    for index in 1..=following {
                        more(self, index, 6 * (following - index));
                    }
                    self.add_all([I::I64ExtendI32U, I::Return]);
                    self.close();
                }
                self.add_all([I::LocalGet(first), I::I32Const(0x07), I::I32And]);
                self.add_all([I::I32Const(18), I::I32Shl]);
                for index in 1..=3 {
                    more(self, index, 6 * (3 - index));
                }
                self.add(I::I64ExtendI32U);
            }
            _ => self.string_piece_body(helper),
        }
    }

    /// For `slice(from, to)`: stops the program unless both numbers are from 0
    /// to the number in the variable `count`, and the first one isn't the
    /// bigger one. The parameters are the value, the two numbers and the
    /// messages.
    pub fn slice_check(&mut self, count: u32) {
        let long = [I::LocalGet(count), I::I64ExtendI32U];
        // Without a sign, a negative number is a huge one.
        self.add(I::LocalGet(1));
        self.add_all(long.clone());
        self.add(I::I64GtU);
        self.add(I::LocalGet(2));
        self.add_all(long.clone());
        self.add_all([I::I64GtU, I::I32Or]);
        self.add_all([I::LocalGet(1), I::LocalGet(2), I::I64GtS, I::I32Or]);
        self.open(I::If(BlockType::Empty));
        self.add_all([I::LocalGet(3), I::LocalGet(1), I::LocalGet(2)]);
        self.add_all(long);
        self.add(I::Call(self.context.runtime.panic_length));
        self.add(I::Unreachable);
        self.close();
    }
}
