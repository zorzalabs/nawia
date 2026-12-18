//! Puts a module together: the runtime, and behind it what the program adds.
//!
//! In WebAssembly, types, functions and globals are known by their numbers.
//! Everything new goes behind what is already there, so the numbers inside of
//! the runtime stay right, and nothing in it has to change.

use std::collections::BTreeSet;

use wasm_encoder::{
    CodeSection, ConstExpr, DataSection, ElementSection, Elements, Encode, ExportKind,
    ExportSection, FunctionSection, GlobalSection, GlobalType, Instruction, MemorySection,
    MemoryType, NameMap, NameSection, RawSection, Section, SectionId, TypeSection, ValType,
};

use crate::function::Code;
use crate::runtime::{Reader, Runtime};

/// The size of a page of memory.
const PAGE: u64 = 1 << 16;

/// How much memory behind the data is always there. The text of a number
/// fits into it. Longer text makes the memory grow first.
pub(crate) const SCRATCH: u32 = 64;

struct Function {
    name: String,
    ty: u32,
    /// It gets its number first, so that code can call it before it is ready.
    code: Option<Code>,
}

/// What a program adds to the runtime.
pub(crate) struct Module {
    functions: Vec<Function>,
    first_function: u32,
    /// The functions that are used as values. WebAssembly wants a list of them.
    values: BTreeSet<u32>,
    globals: Vec<(ValType, bool)>,
    first_global: u32,
    /// The global with the address of the free memory behind the data.
    pub scratch: u32,
    exports: Vec<(&'static str, u32)>,
}

impl Module {
    pub fn new(runtime: &Runtime) -> Self {
        let mut module = Module {
            functions: Vec::new(),
            first_function: runtime.functions,
            values: BTreeSet::new(),
            globals: Vec::new(),
            first_global: runtime.globals,
            scratch: 0,
            exports: Vec::new(),
        };
        module.scratch = module.new_global(ValType::I32, false);
        module
    }

    /// Adds a variable for the whole program. It starts with 0, or with no
    /// object.
    pub fn global(&mut self, ty: ValType) -> u32 {
        self.new_global(ty, true)
    }

    fn new_global(&mut self, ty: ValType, mutable: bool) -> u32 {
        self.globals.push((ty, mutable));
        self.first_global + self.globals.len() as u32 - 1
    }

    /// Lets the world outside read a global.
    pub fn export_global(&mut self, name: &'static str, global: u32) {
        self.exports.push((name, global));
    }

    /// Gives a function its number. Its code comes with
    /// [`define`](Self::define).
    pub fn declare(&mut self, name: &str, ty: u32) -> u32 {
        self.functions.push(Function {
            name: name.to_string(),
            ty,
            code: None,
        });
        self.first_function + self.functions.len() as u32 - 1
    }

    pub fn define(&mut self, function: u32, code: Code) {
        self.functions[(function - self.first_function) as usize].code = Some(code);
    }

    /// Notes that a function is used as a value.
    #[expect(dead_code, reason = "for closures, which come next")]
    pub fn use_as_value(&mut self, function: u32) {
        self.values.insert(function);
    }

    /// The bytes of the module. It starts with the function `start`, and `data`
    /// goes to the free memory behind that of the runtime.
    pub fn finish(
        &self,
        runtime: &Runtime,
        types: &TypeSection,
        start: u32,
        data: &[u8],
    ) -> Vec<u8> {
        // An address that is a multiple of 8, because the runtime stores
        // numbers there.
        let scratch = (u64::from(runtime.free_memory) + data.len() as u64).next_multiple_of(8);
        let mut functions = FunctionSection::new();
        let mut code = CodeSection::new();
        let mut names = NameMap::new();
        for (number, function) in self.functions.iter().enumerate() {
            functions.function(function.ty);
            let ready = function
                .code
                .as_ref()
                .expect("every function gets its code");
            let mut body =
                wasm_encoder::Function::new_with_locals_types(ready.locals.iter().copied());
            for instruction in &ready.instructions {
                body.instruction(instruction);
            }
            body.instruction(&Instruction::End);
            code.function(&body);
            // Engines show the names if they have to stop a program on their
            // own.
            names.append(self.first_function + number as u32, &function.name);
        }
        let mut globals = GlobalSection::new();
        for (index, &(ty, mutable)) in self.globals.iter().enumerate() {
            let start = match ty {
                _ if self.first_global + index as u32 == self.scratch => {
                    ConstExpr::i32_const(scratch as i32)
                }
                ValType::I64 => ConstExpr::i64_const(0),
                ValType::F64 => ConstExpr::f64_const(0.0.into()),
                ValType::Ref(ty) => ConstExpr::ref_null(ty.heap_type),
                _ => ConstExpr::i32_const(0),
            };
            let ty = GlobalType {
                val_type: ty,
                mutable,
                shared: false,
            };
            globals.global(ty, &start);
        }

        let mut module = wasm_encoder::Module::new();
        let mut add = |id: u8, content: &[u8]| {
            module.section(&RawSection { id, data: content });
        };
        for &(id, content) in &runtime.sections {
            let is = |other: SectionId| id == other as u8;
            if is(SectionId::Type) {
                add(id, &joined(content, types));
            } else if is(SectionId::Function) {
                add(id, &joined(content, &functions));
            } else if is(SectionId::Global) {
                add(id, &joined(content, &globals));
            } else if is(SectionId::Element) {
                let mut section = ElementSection::new();
                if !self.values.is_empty() {
                    let values: Vec<u32> = self.values.iter().copied().collect();
                    section.declared(Elements::Functions(values.into()));
                }
                add(id, &joined(content, &section));
            } else if is(SectionId::Code) {
                add(id, &joined(content, &code));
            } else if is(SectionId::Data) {
                let mut section = DataSection::new();
                let address = ConstExpr::i32_const(runtime.free_memory as i32);
                section.active(0, &address, data.iter().copied());
                add(id, &joined(content, &section));
            } else if is(SectionId::Memory) {
                let size = scratch + u64::from(SCRATCH);
                let mut section = MemorySection::new();
                section.memory(MemoryType {
                    minimum: size.div_ceil(PAGE),
                    maximum: None,
                    memory64: false,
                    shared: false,
                    page_size_log2: None,
                });
                add(id, content_of(&section).as_slice());
            } else if is(SectionId::Export) {
                // The functions of the runtime are nobody else's business.
                let mut section = ExportSection::new();
                section.export("memory", ExportKind::Memory, 0);
                section.export("_start", ExportKind::Func, start);
                for &(name, global) in &self.exports {
                    section.export(name, ExportKind::Global, global);
                }
                add(id, content_of(&section).as_slice());
            } else {
                add(id, content);
            }
        }
        let mut section = NameSection::new();
        section.functions(&names);
        module.section(&section);
        module.finish()
    }
}

/// A section without its length.
fn content_of(section: &impl Section) -> Vec<u8> {
    let mut bytes = Vec::new();
    Encode::encode(section, &mut bytes);
    let mut reader = Reader(&bytes);
    let length = reader.number();
    reader.bytes(length).to_vec()
}

/// Two sections of the same kind as one. Each is a list: how many things there
/// are, and then the things.
fn joined(old: &[u8], new: &impl Section) -> Vec<u8> {
    let new = content_of(new);
    let (mut old, mut new) = (Reader(old), Reader(&new));
    let mut bytes = Vec::new();
    (old.number() + new.number()).encode(&mut bytes);
    bytes.extend_from_slice(old.0);
    bytes.extend_from_slice(new.0);
    bytes
}
