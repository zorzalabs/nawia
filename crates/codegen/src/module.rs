//! Puts a module together: the runtime, and behind it what the program adds.
//!
//! In WebAssembly, types, functions and globals are known by their numbers.
//! Everything new goes behind what is already there, so the numbers inside of
//! the runtime stay right, and nothing in it has to change.

use std::collections::HashMap;

use wasm_encoder::{
    CodeSection, ConstExpr, DataSection, Encode, ExportKind, ExportSection, FunctionSection,
    GlobalSection, GlobalType, Instruction, MemorySection, MemoryType, NameMap, NameSection,
    RawSection, Section, SectionId, TypeSection, ValType,
};

use crate::function::Code;
use crate::runtime::{Reader, Runtime};

/// The size of a page of memory.
const PAGE: u64 = 1 << 16;

/// Parameters and result.
type Signature = (Vec<ValType>, Option<ValType>);

/// What a program adds to the runtime.
pub(crate) struct Module {
    types: TypeSection,
    /// The number of each type that is already there.
    known_types: HashMap<Signature, u32>,
    first_type: u32,
    functions: FunctionSection,
    first_function: u32,
    code: CodeSection,
    names: NameMap,
    globals: GlobalSection,
    first_global: u32,
}

impl Module {
    pub fn new(runtime: &Runtime) -> Self {
        Module {
            types: TypeSection::new(),
            known_types: HashMap::new(),
            first_type: runtime.types,
            functions: FunctionSection::new(),
            first_function: runtime.functions,
            code: CodeSection::new(),
            names: NameMap::new(),
            globals: GlobalSection::new(),
            first_global: runtime.globals,
        }
    }

    /// Adds a variable for the whole program. It starts with 0.
    pub fn global(&mut self, ty: ValType) -> u32 {
        let zero = match ty {
            ValType::I64 => ConstExpr::i64_const(0),
            ValType::F64 => ConstExpr::f64_const(0.0.into()),
            _ => ConstExpr::i32_const(0),
        };
        let ty = GlobalType {
            val_type: ty,
            mutable: true,
            shared: false,
        };
        self.globals.global(ty, &zero);
        self.first_global + self.globals.len() - 1
    }

    /// Adds a function and gives back its number.
    pub fn function(
        &mut self,
        name: &str,
        params: Vec<ValType>,
        result: Option<ValType>,
        code: Code,
    ) -> u32 {
        let ty = self.signature((params, result));
        self.functions.function(ty);
        let mut body = wasm_encoder::Function::new_with_locals_types(code.locals);
        for instruction in &code.instructions {
            body.instruction(instruction);
        }
        body.instruction(&Instruction::End);
        self.code.function(&body);
        let index = self.first_function + self.functions.len() - 1;
        // Engines show the names if they have to stop a program on their own.
        self.names.append(index, name);
        index
    }

    fn signature(&mut self, signature: Signature) -> u32 {
        let next = self.first_type + self.types.len();
        *self.known_types.entry(signature).or_insert_with_key(|ty| {
            self.types.ty().function(ty.0.iter().copied(), ty.1);
            next
        })
    }

    /// The bytes of the module. It starts with the function `start`, and `data`
    /// goes to the free memory behind that of the runtime.
    pub fn finish(&self, runtime: &Runtime, start: u32, data: &[u8]) -> Vec<u8> {
        let mut module = wasm_encoder::Module::new();
        let mut add = |id: u8, content: &[u8]| {
            module.section(&RawSection { id, data: content });
        };
        for &(id, content) in &runtime.sections {
            let is = |other: SectionId| id == other as u8;
            if is(SectionId::Type) {
                add(id, &joined(content, &self.types));
            } else if is(SectionId::Function) {
                add(id, &joined(content, &self.functions));
            } else if is(SectionId::Global) {
                add(id, &joined(content, &self.globals));
            } else if is(SectionId::Code) {
                add(id, &joined(content, &self.code));
            } else if is(SectionId::Data) {
                let mut section = DataSection::new();
                let address = ConstExpr::i32_const(runtime.free_memory as i32);
                section.active(0, &address, data.iter().copied());
                add(id, &joined(content, &section));
            } else if is(SectionId::Memory) {
                let size = u64::from(runtime.free_memory) + data.len() as u64;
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
                add(id, content_of(&section).as_slice());
            } else {
                add(id, content);
            }
        }
        let mut names = NameSection::new();
        names.functions(&self.names);
        module.section(&names);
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
