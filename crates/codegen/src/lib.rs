//! Turns a typed tree into a WebAssembly module.
//!
//! The module uses WASI preview 1 for its output and its exit code, so it runs
//! with `wasmtime program.wasm`. See `docs/DESIGN.md` §6.

mod errors;
mod function;
mod messages;
mod module;
mod operators;
mod runtime;
mod support;

use nawia_diagnostics::{Diagnostic, SourceFile};
use nawia_types::tree::Program;
use nawia_types::{FunctionId, Type};
use wasm_encoder::ValType;

pub use errors::CODEGEN_CODES;
use function::Builder;
use messages::Messages;
use module::Module;
use runtime::Runtime;

/// Makes a WebAssembly module out of a program. `file` is its source, which the
/// messages of panics show.
///
/// Not everything can be compiled yet. If the program uses something that
/// can't, the result is one message for each kind of thing.
pub fn compile(program: &Program, file: &SourceFile) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let missing = support::missing(program);
    if !missing.is_empty() {
        return Err(missing);
    }
    let runtime = Runtime::load();
    let mut context = Context {
        program,
        messages: Messages::new(file, runtime.free_memory),
        module: Module::new(&runtime),
        globals: Vec::new(),
        runtime,
    };
    Ok(context.program())
}

/// What all functions of a program share while they are compiled.
struct Context<'p> {
    program: &'p Program,
    runtime: Runtime,
    messages: Messages<'p>,
    module: Module,
    /// The global that holds each constant, if it has a value.
    globals: Vec<Option<u32>>,
}

impl Context<'_> {
    fn program(&mut self) -> Vec<u8> {
        let program = self.program;
        for constant in &program.constants {
            let ty = value_type(&constant.value.ty);
            let global = ty.map(|ty| self.module.global(ty));
            self.globals.push(global);
        }
        for function in &program.functions {
            let params = function.params.iter();
            let params = params.filter_map(|param| value_type(&function.locals[param.0].ty));
            let result = value_type(&function.result);
            let code = Builder::new(self, function).function(function);
            self.module
                .function(&function.name, params.collect(), result, code);
        }
        let start = self.start();
        let start = self.module.function("_start", Vec::new(), None, start);
        self.module
            .finish(&self.runtime, start, self.messages.bytes())
    }

    /// The code that runs first: it works out the constants and calls `main`.
    fn start(&mut self) -> function::Code {
        let program = self.program;
        let mut builder = Builder::empty(self);
        for id in &program.constant_order {
            builder.constant(*id, &program.constants[id.0].value);
        }
        if let Some(main) = program.main {
            builder.call(main);
        }
        builder.finish()
    }

    /// The number of a function of the program in the module.
    fn index(&self, function: FunctionId) -> u32 {
        self.runtime.functions + function.0 as u32
    }
}

/// How WebAssembly stores a value of this type. `()` needs no place at all, and
/// code of the type `Never` has no value.
fn value_type(ty: &Type) -> Option<ValType> {
    match ty {
        Type::Int => Some(ValType::I64),
        Type::Float => Some(ValType::F64),
        Type::Bool => Some(ValType::I32),
        _ => None,
    }
}
