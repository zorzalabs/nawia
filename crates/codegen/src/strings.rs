//! Strings. A String is an object with its bytes in UTF-8, and it never
//! changes. The engine has nothing ready for text, so the functions here are
//! written instruction by instruction.

use nawia_diagnostics::Span;
use nawia_interp::panics;
use nawia_types::Type;
use nawia_types::tree::{BinaryOp, Expr, ExprKind};
use wasm_encoder::{BlockType, HeapType, Instruction as I, MemArg, MemArgTarget, ValType};

use crate::function::{Builder, Flow, Use, field_get, field_set};
use crate::helpers::{Helper, Shape};
use crate::layout::reference;

/// One byte of the memory.
const BYTE: MemArg = MemArg {
    offset: 0,
    align: 0,
    target: MemArgTarget::Memory(0),
    ordering: None,
};

/// The fields of text that is still growing.
const BYTES: u32 = 0;
const USED: u32 = 1;
const NEXT: u32 = 2;

/// How many bytes new text has room for.
const FIRST_ROOM: i32 = 16;

/// The most room that text may have to be kept for the next use. Text that
/// grew bigger is given up, so that one long String doesn't hold on to its
/// memory for the rest of the program.
const KEPT_ROOM: i32 = 4096;

/// How many texts are kept at most. More than one is in use at a time when
/// the code inside of a `"{...}"` builds text too.
const KEPT_TEXTS: i32 = 8;

/// An Int that is being written as text, in variables.
struct Digits {
    /// 1 if it is below zero.
    negative: u32,
    /// The number without its sign.
    magnitude: u32,
    /// How many digits that has.
    count: u32,
}

/// How text looks inside of another value, between quotes.
const ESCAPES: [(u8, u8); 6] = [
    (b'"', b'"'),
    (b'\\', b'\\'),
    (b'\n', b'n'),
    (b'\t', b't'),
    (b'\r', b'r'),
    (0, b'0'),
];

impl Builder<'_, '_> {
    /// Puts a String on the stack that is known now. Every program makes each
    /// of them once, when it starts.
    pub fn string(&mut self, text: &str) {
        let global = self.context.literal(text);
        self.add(I::GlobalGet(global));
    }

    pub fn scratch_address(&mut self) {
        self.add(I::GlobalGet(self.context.module.scratch));
    }

    /// Puts new text on the stack that can grow. [`Helper::Finish`] makes a
    /// String of it.
    pub fn new_text(&mut self) {
        self.help(Helper::NewText);
    }

    /// Makes sure that the text in the first parameter has room for as many
    /// bytes more as the variable `extra` says. Mostly it has, so only the
    /// growing is a call.
    fn reserve(&mut self, extra: u32) {
        let text = self.context.layout.text;
        self.add_all([I::LocalGet(0), field_get(text, USED), I::LocalGet(extra)]);
        self.add_all([I::I32Add, I::LocalGet(0), field_get(text, BYTES)]);
        self.add_all([I::ArrayLen, I::I32GtU]);
        self.open(I::If(BlockType::Empty));
        self.add_all([I::LocalGet(0), I::LocalGet(extra)]);
        self.help(Helper::Reserve);
        self.close();
    }

    /// Takes the Int in the variable `value` apart, to write it as text.
    fn digits_of(&mut self, value: u32) -> Digits {
        let (negative, count) = (self.local(ValType::I32), self.local(ValType::I32));
        let (magnitude, limit) = (self.local(ValType::I64), self.local(ValType::I64));
        self.add_all([I::LocalGet(value), I::I64Const(0), I::I64LtS]);
        self.add(I::LocalSet(negative));
        // Without its sign, the smallest Int doesn't fit into an Int. So from
        // here on the number counts as one without a sign, where it does.
        self.add_all([I::I64Const(0), I::LocalGet(value), I::I64Sub]);
        self.add_all([I::LocalGet(value), I::LocalGet(negative), I::Select]);
        self.add(I::LocalSet(magnitude));
        // One digit more for each power of ten that the number reaches. The
        // largest one is 10 to the 19th, which still fits.
        self.add_all([I::I32Const(1), I::LocalSet(count)]);
        self.add_all([I::I64Const(10), I::LocalSet(limit)]);
        let exit = self.open(I::Block(BlockType::Empty));
        let round = self.open(I::Loop(BlockType::Empty));
        self.add_all([I::LocalGet(magnitude), I::LocalGet(limit), I::I64LtU]);
        self.add(I::BrIf(self.distance(exit)));
        self.add_all([I::LocalGet(count), I::I32Const(1), I::I32Add]);
        self.add(I::LocalSet(count));
        self.add_all([I::LocalGet(limit), I::I64Const(10), I::I64Mul]);
        self.add(I::LocalSet(limit));
        self.add(I::Br(self.distance(round)));
        self.close();
        self.close();
        Digits {
            negative,
            magnitude,
            count,
        }
    }

    /// Writes the digits of a number into `bytes`, so that they end right
    /// before the position `end`. Both variables are used up. The last digit
    /// comes first, because it is the one that a division gives.
    fn write_digits(&mut self, bytes: u32, end: u32, magnitude: u32) {
        let string = self.context.layout.string;
        let round = self.open(I::Loop(BlockType::Empty));
        self.add_all([I::LocalGet(bytes), I::LocalGet(end), I::I32Const(1)]);
        self.add_all([I::I32Sub, I::LocalTee(end)]);
        self.add_all([I::LocalGet(magnitude), I::I64Const(10), I::I64RemU]);
        self.add_all([I::I32WrapI64, I::I32Const(b'0'.into()), I::I32Add]);
        self.add(I::ArraySet(string));
        self.add_all([I::LocalGet(magnitude), I::I64Const(10), I::I64DivU]);
        self.add_all([I::LocalTee(magnitude), I::I64Const(0), I::I64Ne]);
        self.add(I::BrIf(self.distance(round)));
        self.close();
    }

    /// Puts the text of the Int in the variable `value` on the stack, as a
    /// new String.
    pub fn int_text(&mut self, value: u32) {
        let string = self.context.layout.string;
        let out = self.local(reference(string));
        let end = self.local(ValType::I32);
        let digits = self.digits_of(value);
        self.add_all([I::LocalGet(digits.negative), I::LocalGet(digits.count)]);
        self.add_all([I::I32Add, I::LocalTee(end)]);
        self.add_all([I::ArrayNewDefault(string), I::LocalSet(out)]);
        self.add(I::LocalGet(digits.negative));
        self.open(I::If(BlockType::Empty));
        self.add_all([I::LocalGet(out), I::I32Const(0)]);
        self.add_all([I::I32Const(b'-'.into()), I::ArraySet(string)]);
        self.close();
        self.write_digits(out, end, digits.magnitude);
        self.add(I::LocalGet(out));
    }

    /// `"a {b} c"`. Each value becomes text before the next one is worked out.
    pub fn interpolation(&mut self, parts: &[Expr]) -> Flow {
        let ty = reference(self.context.layout.text);
        let text = self.temp(ty);
        self.new_text();
        self.add(I::LocalSet(text));
        for part in parts {
            self.add(I::LocalGet(text));
            match &part.kind {
                ExprKind::String(part) => {
                    self.string(part);
                    self.help(Helper::Append);
                }
                _ => {
                    self.eval(part, Use::Peek)?;
                    self.write_text(&part.ty);
                }
            }
        }
        self.add(I::LocalGet(text));
        self.help(Helper::Finish);
        self.free(ty, text);
        Flow::Continue(())
    }

    /// Adds the value on the stack to the growing text below it, the way
    /// `print` shows it.
    fn write_text(&mut self, ty: &Type) {
        self.help(match ty {
            Type::String => Helper::Append,
            _ => Helper::Write(ty.clone()),
        });
    }

    /// Turns the value on the stack into a String.
    pub fn as_text(&mut self, ty: &Type) {
        if *ty != Type::String {
            self.help(Helper::Text(ty.clone()));
        }
    }

    /// Prints the value on the stack.
    pub fn print(&mut self, ty: &Type) {
        let runtime = &self.context.runtime;
        match ty {
            Type::Int => self.add(I::Call(runtime.print_int)),
            Type::Float => self.add(I::Call(runtime.floats().print_float)),
            Type::Bool => self.add(I::Call(runtime.print_bool)),
            Type::Unit => self.add(I::Call(runtime.print_unit)),
            _ => {
                self.as_text(ty);
                self.help(Helper::PrintString);
            }
        }
    }

    /// An operator on the two Strings on the stack.
    pub fn string_operator(&mut self, op: BinaryOp) {
        let compare = |code: &mut Self, check: I<'static>| {
            code.help(Helper::StringCompare);
            code.add_all([I::I32Const(0), check]);
        };
        match op {
            BinaryOp::Add => self.help(Helper::Concat),
            BinaryOp::Equal => self.help(Helper::StringEqual),
            BinaryOp::NotEqual => {
                self.help(Helper::StringEqual);
                self.add(I::I32Eqz);
            }
            BinaryOp::Less => compare(self, I::I32LtS),
            BinaryOp::LessEqual => compare(self, I::I32LeS),
            BinaryOp::Greater => compare(self, I::I32GtS),
            BinaryOp::GreaterEqual => compare(self, I::I32GeS),
            _ => unreachable!("the checker allows nothing else on Strings"),
        }
    }

    /// `panic(message)`
    pub fn panic_with(&mut self, message: &Expr, span: Span) -> Flow {
        if let ExprKind::String(text) = &message.kind {
            // Everything is known now.
            self.message(&panics::by_program(text, span));
            self.add_all([I::I64Const(0), I::I64Const(0)]);
            self.panic();
            return Flow::Break(());
        }
        self.eval(message, Use::Peek)?;
        let marks = self.context.messages.marks;
        self.panic_with_text(None, |title, rest| {
            panics::by_program(&program_text(title, rest, marks.title, marks.rest), span)
        });
        Flow::Break(())
    }

    /// Stops the program with a text of its own, which is on the stack. If
    /// `label` is the type of a value, that value is on the stack too, above
    /// the text, and its own text goes next to the underlined code.
    ///
    /// The first line of the text is the title, and the others come below. Both
    /// can be missing, so `message` gives each of the four messages: it is told
    /// whether there is a title, and whether there are more lines.
    pub fn panic_with_text(
        &mut self,
        label: Option<&Type>,
        message: impl Fn(bool, bool) -> nawia_diagnostics::Diagnostic,
    ) {
        let table = self.text_table(message);
        self.stop_with_text(label, I::I32Const(table));
    }

    /// The four messages for a text of the program, as a list from which the
    /// runtime chooses.
    pub fn text_table(
        &mut self,
        message: impl Fn(bool, bool) -> nawia_diagnostics::Diagnostic,
    ) -> i32 {
        // In the order in which the runtime counts them.
        let messages = [(true, true), (false, true), (true, false), (false, false)]
            .map(|(title, rest)| self.context.messages.add(&message(title, rest)));
        self.context.messages.table(&messages)
    }

    /// Like [`panic_with_text`](Self::panic_with_text), with the list of
    /// messages that the instruction `table` puts on the stack.
    pub fn stop_with_text(&mut self, label: Option<&Type>, table: I<'static>) {
        let length = self.temp(ValType::I32);
        let end = self.temp(ValType::I32);
        if let Some(ty) = label {
            // The value becomes text first. That can run code of the
            // program, which is free to use the memory for texts of its own.
            self.as_text(ty);
            let string = reference(self.context.layout.string);
            let held = self.temp(string);
            self.add(I::LocalSet(held));
            self.add(I::I32Const(0));
            self.help(Helper::ToMemory);
            self.add(I::LocalSet(length));
            // The label goes behind the text in the memory.
            self.add_all([I::LocalGet(held), I::LocalGet(length)]);
            self.help(Helper::ToMemory);
            self.add(I::LocalSet(end));
            self.free(string, held);
        } else {
            self.add(I::I32Const(0));
            self.help(Helper::ToMemory);
            self.add_all([I::LocalTee(length), I::LocalSet(end)]);
        }
        self.add(table);
        self.scratch_address();
        self.add(I::LocalGet(length));
        self.scratch_address();
        self.add_all([I::LocalGet(length), I::I32Add]);
        self.add_all([I::LocalGet(end), I::LocalGet(length), I::I32Sub]);
        self.add(I::Call(self.context.runtime.panic_text));
        self.add(I::Unreachable);
        self.free(ValType::I32, length);
        self.free(ValType::I32, end);
    }

    // The functions.

    pub fn string_shape(&mut self, helper: &Helper) -> Shape {
        let layout = &self.context.layout;
        let string = reference(layout.string);
        let text = reference(layout.text);
        let int = ValType::I32;
        let (name, params, result) = match helper {
            Helper::NewText => ("new text", vec![], Some(text)),
            Helper::FromMemory => ("String from memory", vec![int, int], Some(string)),
            Helper::ToMemory => ("String to memory", vec![string, int], Some(int)),
            Helper::Concat => ("String + String", vec![string, string], Some(string)),
            Helper::StringEqual => ("String == String", vec![string, string], Some(int)),
            Helper::StringCompare => ("String < String", vec![string, string], Some(int)),
            Helper::Reserve => ("room for text", vec![text, int], None),
            Helper::Append => ("add text", vec![text, string], None),
            Helper::PushByte => ("add a byte to text", vec![text, int], None),
            Helper::AppendMemory => ("add text from memory", vec![text, int], None),
            Helper::Finish => ("text to String", vec![text], Some(string)),
            Helper::WriteInt => ("add the text of an Int", vec![text, ValType::I64], None),
            Helper::WriteFloat => ("add the text of a Float", vec![text, ValType::F64], None),
            Helper::WriteQuoted => ("add a String in quotes", vec![text, string], None),
            Helper::PrintString => ("print", vec![string], None),
            Helper::StringLength => ("String.length", vec![string], Some(int)),
            Helper::Offset => ("where a character starts", vec![string, int], Some(int)),
            Helper::StringSlice => {
                let long = ValType::I64;
                ("String.slice", vec![string, long, long, int], Some(string))
            }
            Helper::MatchesAt => ("String at a place", vec![string, string, int], Some(int)),
            Helper::Find => ("find a String", vec![string, string, int], Some(int)),
            Helper::Contains => ("String.contains", vec![string, string], Some(int)),
            Helper::EndsWith => ("String.ends_with", vec![string, string], Some(int)),
            Helper::Chars => {
                let chars = Type::Array(Box::new(Type::String));
                ("String.chars", vec![string], self.value_type(&chars))
            }
            Helper::ParseInt => {
                let option = Type::Option(Box::new(Type::Int));
                ("String.parse_int", vec![string], self.value_type(&option))
            }
            Helper::ParseFloat => {
                let option = Type::Option(Box::new(Type::Float));
                ("String.parse_float", vec![string], self.value_type(&option))
            }
            Helper::CodePoint => ("String.code_point", vec![string, int], Some(ValType::I64)),
            _ => return self.string_piece_shape(helper),
        };
        Shape::new(name, params, result)
    }

    pub fn string_body(&mut self, helper: &Helper) {
        let string = self.context.layout.string;
        let text = self.context.layout.text;
        let int = ValType::I32;
        let item = I::ArrayGetU(string);
        let copy = I::ArrayCopy {
            array_type_index_dst: string,
            array_type_index_src: string,
        };
        match helper {
            // Most text is short and soon done. So the object that the last
            // one grew in is used again, and a program that builds a million
            // Strings makes a million objects and not three million.
            Helper::NewText => {
                let (spare, count) = self.context.spare_texts();
                let nothing = I::RefNull(HeapType::Concrete(text));
                let kept = self.local(reference(text));
                self.add_all([I::GlobalGet(spare), I::LocalTee(kept), I::RefIsNull]);
                self.open(I::If(BlockType::Empty));
                if let Some(texts) = self.context.texts {
                    self.add_all([I::GlobalGet(texts), I::I32Const(1), I::I32Add]);
                    self.add(I::GlobalSet(texts));
                }
                self.add_all([I::I32Const(FIRST_ROOM), I::ArrayNewDefault(string)]);
                self.add_all([I::I32Const(0), nothing.clone(), I::StructNew(text)]);
                self.add(I::Return);
                self.close();
                // The one that waited behind it is the first one now.
                self.add_all([I::LocalGet(kept), field_get(text, NEXT)]);
                self.add(I::GlobalSet(spare));
                self.add_all([I::GlobalGet(count), I::I32Const(1), I::I32Sub]);
                self.add(I::GlobalSet(count));
                self.add_all([I::LocalGet(kept), nothing, field_set(text, NEXT)]);
                self.add_all([I::LocalGet(kept), I::I32Const(0), field_set(text, USED)]);
                self.add(I::LocalGet(kept));
            }
            // (address, length)
            Helper::FromMemory => {
                let out = self.local(reference(string));
                let index = self.local(int);
                self.add_all([I::LocalGet(1), I::ArrayNewDefault(string), I::LocalSet(out)]);
                self.count_up(index, 1, |code| {
                    code.add_all([I::LocalGet(out), I::LocalGet(index)]);
                    code.add_all([I::LocalGet(0), I::LocalGet(index), I::I32Add]);
                    code.add_all([I::I32Load8U(BYTE), I::ArraySet(string)]);
                });
                self.add(I::LocalGet(out));
            }
            // (string, offset): copies the bytes to the free memory, `offset`
            // bytes from its start, and gives back the offset of their end.
            Helper::ToMemory => {
                let (length, index) = (self.local(int), self.local(int));
                let (start, end) = (self.local(int), self.local(int));
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalSet(length)]);
                self.scratch_address();
                self.add_all([I::LocalGet(1), I::I32Add, I::LocalTee(start)]);
                // One byte more, so that a newline fits behind the text.
                self.add_all([I::LocalGet(length), I::I32Add, I::I32Const(1), I::I32Add]);
                self.add(I::LocalSet(end));
                // The memory grows in pages of 64 KB.
                let size = [I::MemorySize(0), I::I32Const(16), I::I32Shl];
                self.add(I::LocalGet(end));
                self.add_all(size.clone());
                self.add(I::I32GtU);
                self.open(I::If(BlockType::Empty));
                self.add(I::LocalGet(end));
                self.add_all(size);
                self.add_all([I::I32Sub, I::I32Const(0xffff), I::I32Add]);
                self.add_all([I::I32Const(16), I::I32ShrU, I::MemoryGrow(0)]);
                self.add_all([I::I32Const(-1), I::I32Eq]);
                // The engine has no more memory to give.
                self.open(I::If(BlockType::Empty));
                self.add(I::Unreachable);
                self.close();
                self.close();
                self.count_up(index, length, |code| {
                    code.add_all([I::LocalGet(start), I::LocalGet(index), I::I32Add]);
                    code.add_all([I::LocalGet(0), I::LocalGet(index), item.clone()]);
                    code.add(I::I32Store8(BYTE));
                });
                self.add_all([I::LocalGet(1), I::LocalGet(length), I::I32Add]);
            }
            Helper::Concat => {
                let (first, second) = (self.local(int), self.local(int));
                let out = self.local(reference(string));
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalSet(first)]);
                self.add_all([I::LocalGet(1), I::ArrayLen, I::LocalSet(second)]);
                self.add_all([I::LocalGet(first), I::LocalGet(second), I::I32Add]);
                self.add_all([I::ArrayNewDefault(string), I::LocalSet(out)]);
                self.add_all([I::LocalGet(out), I::I32Const(0), I::LocalGet(0)]);
                self.add_all([I::I32Const(0), I::LocalGet(first), copy.clone()]);
                self.add_all([I::LocalGet(out), I::LocalGet(first), I::LocalGet(1)]);
                self.add_all([I::I32Const(0), I::LocalGet(second), copy]);
                self.add(I::LocalGet(out));
            }
            Helper::StringEqual => {
                let (length, index) = (self.local(int), self.local(int));
                // A String never changes, so an object is equal to itself.
                self.add_all([I::LocalGet(0), I::LocalGet(1), I::RefEq]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::I32Const(1), I::Return]);
                self.close();
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalTee(length)]);
                self.add_all([I::LocalGet(1), I::ArrayLen, I::I32Ne]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::I32Const(0), I::Return]);
                self.close();
                self.count_up(index, length, |code| {
                    code.add_all([I::LocalGet(0), I::LocalGet(index), item.clone()]);
                    code.add_all([I::LocalGet(1), I::LocalGet(index), item.clone()]);
                    code.add(I::I32Ne);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::I32Const(0), I::Return]);
                    code.close();
                });
                self.add(I::I32Const(1));
            }
            // Gives -1, 0 or 1. The order of bytes in UTF-8 is also the order
            // of code points.
            Helper::StringCompare => {
                let (first, second) = (self.local(int), self.local(int));
                let (shorter, index) = (self.local(int), self.local(int));
                let (a, b) = (self.local(int), self.local(int));
                self.add_all([I::LocalGet(0), I::ArrayLen, I::LocalSet(first)]);
                self.add_all([I::LocalGet(1), I::ArrayLen, I::LocalSet(second)]);
                self.add_all([I::LocalGet(first), I::LocalGet(second)]);
                self.add_all([I::LocalGet(first), I::LocalGet(second), I::I32LtU]);
                self.add_all([I::Select, I::LocalSet(shorter)]);
                self.count_up(index, shorter, |code| {
                    code.add_all([I::LocalGet(0), I::LocalGet(index), item.clone()]);
                    code.add(I::LocalSet(a));
                    code.add_all([I::LocalGet(1), I::LocalGet(index), item.clone()]);
                    code.add(I::LocalSet(b));
                    code.add_all([I::LocalGet(a), I::LocalGet(b), I::I32Ne]);
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::I32Const(-1), I::I32Const(1)]);
                    code.add_all([I::LocalGet(a), I::LocalGet(b), I::I32LtU]);
                    code.add_all([I::Select, I::Return]);
                    code.close();
                });
                self.add_all([I::LocalGet(first), I::LocalGet(second), I::I32Eq]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::I32Const(0), I::Return]);
                self.close();
                self.add_all([I::I32Const(-1), I::I32Const(1)]);
                self.add_all([I::LocalGet(first), I::LocalGet(second), I::I32LtU]);
                self.add(I::Select);
            }
            // (text, extra): makes room for `extra` more bytes.
            Helper::Reserve => {
                let (needed, room) = (self.local(int), self.local(int));
                let bytes = self.local(reference(string));
                self.add_all([I::LocalGet(0), field_get(text, USED), I::LocalGet(1)]);
                self.add_all([I::I32Add, I::LocalTee(needed)]);
                self.add_all([I::LocalGet(0), field_get(text, BYTES), I::ArrayLen]);
                self.add_all([I::LocalTee(room), I::I32GtU]);
                self.open(I::If(BlockType::Empty));
                // Twice as much as before, so that adding many small pieces
                // doesn't copy everything each time.
                self.add_all([I::LocalGet(room), I::I32Const(1), I::I32Shl]);
                self.add_all([I::LocalTee(room), I::LocalGet(needed)]);
                self.add_all([I::LocalGet(room), I::LocalGet(needed), I::I32GtU]);
                self.add_all([I::Select, I::ArrayNewDefault(string), I::LocalSet(bytes)]);
                self.add_all([I::LocalGet(bytes), I::I32Const(0)]);
                self.add_all([I::LocalGet(0), field_get(text, BYTES), I::I32Const(0)]);
                self.add_all([I::LocalGet(0), field_get(text, USED), copy]);
                self.add_all([I::LocalGet(0), I::LocalGet(bytes)]);
                self.add(field_set(text, BYTES));
                self.close();
            }
            Helper::Append => {
                let length = self.local(int);
                self.add_all([I::LocalGet(1), I::ArrayLen, I::LocalSet(length)]);
                self.reserve(length);
                self.add_all([I::LocalGet(0), field_get(text, BYTES)]);
                self.add_all([I::LocalGet(0), field_get(text, USED)]);
                self.add_all([I::LocalGet(1), I::I32Const(0), I::LocalGet(length), copy]);
                self.grow_text(length);
            }
            Helper::PushByte => {
                self.add_all([I::LocalGet(0), I::I32Const(1)]);
                self.help(Helper::Reserve);
                self.add_all([I::LocalGet(0), field_get(text, BYTES)]);
                self.add_all([I::LocalGet(0), field_get(text, USED)]);
                self.add_all([I::LocalGet(1), I::ArraySet(string)]);
                self.add_all([I::LocalGet(0), I::LocalGet(0), field_get(text, USED)]);
                self.add_all([I::I32Const(1), I::I32Add, field_set(text, USED)]);
            }
            // (text, length): the bytes are at the start of the free memory.
            Helper::AppendMemory => {
                let index = self.local(int);
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.help(Helper::Reserve);
                self.count_up(index, 1, |code| {
                    code.add_all([I::LocalGet(0), field_get(text, BYTES)]);
                    code.add_all([I::LocalGet(0), field_get(text, USED)]);
                    code.add_all([I::LocalGet(index), I::I32Add]);
                    code.scratch_address();
                    code.add_all([I::LocalGet(index), I::I32Add, I::I32Load8U(BYTE)]);
                    code.add(I::ArraySet(string));
                });
                self.grow_text(1);
            }
            Helper::Finish => {
                let (spare, count) = self.context.spare_texts();
                let (room, out) = (self.local(int), self.local(reference(string)));
                self.add_all([I::LocalGet(0), field_get(text, BYTES), I::ArrayLen]);
                self.add_all([I::LocalTee(room), I::I32Const(KEPT_ROOM), I::I32GtU]);
                self.open(I::If(BlockType::Empty));
                // Long text is not kept, so if its bytes fill their object
                // exactly, they are the String.
                self.add_all([I::LocalGet(0), field_get(text, USED)]);
                self.add_all([I::LocalGet(room), I::I32Eq]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(0), field_get(text, BYTES), I::Return]);
                self.close();
                self.add(I::Else);
                // The String gets a copy of the bytes, and the next text
                // grows where this one did.
                self.add_all([I::GlobalGet(count), I::I32Const(KEPT_TEXTS), I::I32LtS]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(0), I::GlobalGet(spare)]);
                self.add(field_set(text, NEXT));
                self.add_all([I::LocalGet(0), I::GlobalSet(spare)]);
                self.add_all([I::GlobalGet(count), I::I32Const(1), I::I32Add]);
                self.add(I::GlobalSet(count));
                self.close();
                self.close();
                self.add_all([I::LocalGet(0), field_get(text, USED)]);
                self.add_all([I::ArrayNewDefault(string), I::LocalTee(out), I::I32Const(0)]);
                self.add_all([I::LocalGet(0), field_get(text, BYTES), I::I32Const(0)]);
                self.add_all([I::LocalGet(0), field_get(text, USED), copy]);
                self.add(I::LocalGet(out));
            }
            // The digits go straight into the text.
            Helper::WriteInt => {
                let (start, end) = (self.local(int), self.local(int));
                let bytes = self.local(reference(string));
                let digits = self.digits_of(1);
                self.add_all([I::LocalGet(digits.negative), I::LocalGet(digits.count)]);
                self.add_all([I::I32Add, I::LocalSet(end)]);
                self.reserve(end);
                self.add_all([I::LocalGet(0), field_get(text, BYTES), I::LocalSet(bytes)]);
                self.add_all([I::LocalGet(0), field_get(text, USED), I::LocalSet(start)]);
                self.add(I::LocalGet(digits.negative));
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(bytes), I::LocalGet(start)]);
                self.add_all([I::I32Const(b'-'.into()), I::ArraySet(string)]);
                self.close();
                self.add_all([I::LocalGet(0), I::LocalGet(start), I::LocalGet(end)]);
                self.add_all([I::I32Add, I::LocalTee(end), field_set(text, USED)]);
                self.write_digits(bytes, end, digits.magnitude);
            }
            // The runtime writes the digits to the free memory.
            Helper::WriteFloat => {
                self.add_all([I::LocalGet(0), I::LocalGet(1)]);
                self.scratch_address();
                self.add(I::Call(self.context.runtime.floats().float_text));
                self.help(Helper::AppendMemory);
            }
            Helper::WriteQuoted => {
                let (length, index, byte) = (self.local(int), self.local(int), self.local(int));
                let push = |code: &mut Self, byte: I<'static>| {
                    code.add_all([I::LocalGet(0), byte]);
                    code.help(Helper::PushByte);
                };
                push(self, I::I32Const(b'"'.into()));
                self.add_all([I::LocalGet(1), I::ArrayLen, I::LocalSet(length)]);
                self.count_up(index, length, |code| {
                    code.add_all([I::LocalGet(1), I::LocalGet(index), item.clone()]);
                    code.add(I::LocalSet(byte));
                    let done = code.open(I::Block(BlockType::Empty));
                    for (from, to) in ESCAPES {
                        code.add_all([I::LocalGet(byte), I::I32Const(from.into()), I::I32Eq]);
                        code.open(I::If(BlockType::Empty));
                        push(code, I::I32Const(b'\\'.into()));
                        push(code, I::I32Const(to.into()));
                        code.add(I::Br(code.distance(done)));
                        code.close();
                    }
                    push(code, I::LocalGet(byte));
                    code.close();
                });
                push(self, I::I32Const(b'"'.into()));
            }
            Helper::PrintString => {
                let length = self.local(int);
                self.add_all([I::LocalGet(0), I::I32Const(0)]);
                self.help(Helper::ToMemory);
                self.add(I::LocalSet(length));
                self.scratch_address();
                self.add_all([I::LocalGet(length), I::I32Add]);
                self.add_all([I::I32Const(b'\n'.into()), I::I32Store8(BYTE)]);
                self.scratch_address();
                self.add_all([I::LocalGet(length), I::I32Const(1), I::I32Add]);
                self.add(I::Call(self.context.runtime.write_text));
            }
            _ => self.string_method_body(helper),
        }
    }

    /// The text in the first parameter got as many bytes more as the variable
    /// `by` says.
    fn grow_text(&mut self, by: u32) {
        let text = self.context.layout.text;
        self.add_all([I::LocalGet(0), I::LocalGet(0), field_get(text, USED)]);
        self.add_all([I::LocalGet(by), I::I32Add, field_set(text, USED)]);
    }
}

/// A text of a program with these parts, of which only the marks are known.
pub(crate) fn program_text(has_title: bool, has_rest: bool, title: char, rest: char) -> String {
    let mut text = String::new();
    if has_title {
        text.push(title);
    }
    if has_rest {
        text.push('\n');
        text.push(rest);
    }
    text
}
