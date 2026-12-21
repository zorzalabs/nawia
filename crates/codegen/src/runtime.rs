//! Reads the compiled runtime, which is the start of every module.
//!
//! It is a file of our own, so this knows only as much about the format as that
//! file needs. Its source is in `crates/runtime`.

use wasm_encoder::SectionId;

/// Made by `crates/runtime/build.sh`.
const FILE: &[u8] = include_bytes!("runtime.wasm");
/// The same with the maths library and the tables of Unicode.
const FULL_FILE: &[u8] = include_bytes!("runtime_full.wasm");

/// The magic bytes and the version of the format.
const HEADER: usize = 8;

/// The runtime, and the numbers of the functions in it that programs call.
pub(crate) struct Runtime {
    /// The number of each section with its content.
    pub sections: Vec<(u8, &'static [u8])>,
    /// How many functions it has, with the imported ones. The functions of the
    /// program come behind them.
    pub functions: u32,
    /// How many types it has.
    pub types: u32,
    /// How many globals it has.
    pub globals: u32,
    /// Where the memory starts that the runtime doesn't use.
    pub free_memory: u32,
    pub print_int: u32,
    pub print_float: u32,
    pub print_bool: u32,
    pub print_unit: u32,
    /// `panic(message, a, b)`
    pub panic: u32,
    /// `multiply(a, b, too_big, too_small)`
    pub multiply: u32,
    /// `divide(a, b, by_zero, too_big)`
    pub divide: u32,
    /// `remainder(a, b, by_zero)`
    pub remainder: u32,
    /// `float_remainder(a, b)`
    pub float_remainder: u32,
    /// `panic_length(table, a, b, length)`
    pub panic_length: u32,
    /// `panic_text(table, message, message_length, label, label_length)`
    pub panic_text: u32,
    /// `write_text(start, length)`
    pub write_text: u32,
    /// `fail(start, length)`
    pub fail: u32,
    /// `int_text(value, at)` gives the length.
    pub int_text: u32,
    /// `float_text(value, at)` gives the length.
    pub float_text: u32,
    /// `is_int(start, length)`
    pub is_int: u32,
    /// `parse_int(start, length)`
    pub parse_int: u32,
    /// `panic_float(message, value)`
    pub panic_float: u32,
    /// `trim_text(start, length)` gives the start and the end in one number.
    pub trim_text: u32,
    /// `int_abs(a, too_big)`
    pub int_abs: u32,
    /// `int_pow(a, b, negative, too_big, too_small)`
    pub int_pow: u32,
    /// What only the big runtime has.
    pub full: Option<Full>,
}

/// The functions of the big runtime. Only programs that call one of them get
/// it, because it is more than twice as big.
#[derive(Clone, Copy)]
pub(crate) struct Full {
    /// `parse_float(start, length)`
    pub parse_float: u32,
    pub float_pow: u32,
    pub float_exp: u32,
    pub float_ln: u32,
    pub float_sin: u32,
    pub float_cos: u32,
    pub float_tan: u32,
    pub float_atan2: u32,
    /// `fixed_text(value, digits, at)` gives the length.
    pub fixed_text: u32,
    /// `upper_text(start, length, at)` gives the length.
    pub upper_text: u32,
    /// `lower_text(start, length, at)` gives the length.
    pub lower_text: u32,
}

impl Runtime {
    /// `is_full` asks for the bigger one.
    pub fn load(is_full: bool) -> Self {
        let file = match is_full {
            true => FULL_FILE,
            false => FILE,
        };
        let mut reader = Reader(&file[HEADER..]);
        let mut sections = Vec::new();
        while !reader.0.is_empty() {
            let id = reader.byte();
            let length = reader.number();
            sections.push((id, reader.bytes(length)));
        }
        let section = |id: SectionId| {
            let mut all = sections.iter();
            let found = all.find(|(other, _)| *other == id as u8);
            Reader(found.expect("the runtime has this section").1)
        };
        let count = |id| section(id).number();

        let mut exports = Vec::new();
        let mut reader = section(SectionId::Export);
        for _ in 0..reader.number() {
            let length = reader.number();
            let name = reader.bytes(length);
            // Whether it is a function, a global or something else.
            reader.byte();
            exports.push((name, reader.number()));
        }
        let export = |name: &str| {
            let mut all = exports.iter();
            let found = all.find(|(other, _)| *other == name.as_bytes());
            found
                .unwrap_or_else(|| panic!("the runtime has no `{name}`"))
                .1
        };
        Runtime {
            // It imports only functions.
            functions: count(SectionId::Import) + count(SectionId::Function),
            types: count(SectionId::Type),
            globals: count(SectionId::Global),
            free_memory: section(SectionId::Global).global(export("__heap_base")),
            print_int: export("print_int"),
            print_float: export("print_float"),
            print_bool: export("print_bool"),
            print_unit: export("print_unit"),
            panic: export("panic"),
            multiply: export("multiply"),
            divide: export("divide"),
            remainder: export("remainder"),
            float_remainder: export("float_remainder"),
            panic_length: export("panic_length"),
            panic_text: export("panic_text"),
            write_text: export("write_text"),
            fail: export("fail"),
            int_text: export("int_text"),
            float_text: export("float_text"),
            is_int: export("is_int"),
            parse_int: export("parse_int"),
            panic_float: export("panic_float"),
            trim_text: export("trim_text"),
            int_abs: export("int_abs"),
            int_pow: export("int_pow"),
            full: is_full.then(|| Full {
                parse_float: export("parse_float"),
                float_pow: export("float_pow"),
                float_exp: export("float_exp"),
                float_ln: export("float_ln"),
                float_sin: export("float_sin"),
                float_cos: export("float_cos"),
                float_tan: export("float_tan"),
                float_atan2: export("float_atan2"),
                fixed_text: export("fixed_text"),
                upper_text: export("upper_text"),
                lower_text: export("lower_text"),
            }),
            sections,
        }
    }
}

/// Reads the pieces of a module.
pub(crate) struct Reader<'b>(pub &'b [u8]);

impl<'b> Reader<'b> {
    pub fn bytes(&mut self, length: u32) -> &'b [u8] {
        let (bytes, rest) = self.0.split_at(length as usize);
        self.0 = rest;
        bytes
    }

    fn byte(&mut self) -> u8 {
        self.bytes(1)[0]
    }

    /// A number in the format LEB128: seven bits in each byte, the lowest ones
    /// first. The eighth bit says whether there are more.
    pub fn number(&mut self) -> u32 {
        let mut number = 0;
        for shift in (0..32).step_by(7) {
            let byte = self.byte();
            number |= u32::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                break;
            }
        }
        number
    }

    /// The value that the global with this number starts with. In the runtime,
    /// each one has the type `i32` and starts with a constant. That constant is
    /// an address, so it is never negative.
    fn global(&mut self, index: u32) -> u32 {
        self.number();
        let mut value = 0;
        for _ in 0..=index {
            let [_type, _mutable, _const] = self.bytes(3) else {
                unreachable!("these are three bytes");
            };
            value = self.number();
            let _end = self.byte();
        }
        value
    }
}
