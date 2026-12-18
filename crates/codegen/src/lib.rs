//! Turns a typed tree into a WebAssembly module.
//!
//! The module uses WASI preview 1 for its output and its exit code, so it runs
//! with `wasmtime program.wasm`. See `docs/DESIGN.md` §6.

mod errors;
mod function;
mod helpers;
mod layout;
mod messages;
mod module;
mod operators;
mod runtime;
mod support;

use std::collections::HashMap;

use nawia_diagnostics::{Diagnostic, SourceFile};
use nawia_types::FunctionId;
use nawia_types::tree::Program;

pub use errors::CODEGEN_CODES;
use function::Builder;
use helpers::Helper;
use layout::Layout;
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
        layout: Layout::new(program, runtime.types),
        globals: Vec::new(),
        helpers: HashMap::new(),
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
    layout: Layout<'p>,
    /// The global that holds each constant, if it has a value.
    globals: Vec<Option<u32>>,
    /// The functions that the compiler wrote itself.
    helpers: HashMap<Helper, u32>,
}

impl<'p> Context<'p> {
    fn program(&mut self) -> Vec<u8> {
        let program = self.program;
        for constant in &program.constants {
            let ty = self.layout.value(&constant.value.ty);
            let global = ty.map(|ty| self.module.global(ty));
            self.globals.push(global);
        }
        // All of them get their numbers first, because they call each other.
        for function in &program.functions {
            let params = function.params.iter();
            let params: Vec<_> = params
                .filter_map(|param| self.layout.value(&function.locals[param.0].ty))
                .collect();
            let result = self.layout.value(&function.result);
            let ty = self.layout.signature((params, result));
            self.module.declare(&function.name, ty);
        }
        for (number, function) in program.functions.iter().enumerate() {
            let code = Builder::new(self, function).function(function);
            self.module.define(self.index(FunctionId(number)), code);
        }
        let start = self.start();
        let ty = self.layout.signature((Vec::new(), None));
        let index = self.module.declare("_start", ty);
        self.module.define(index, start);
        let types = self.layout.section();
        self.module
            .finish(&self.runtime, &types, index, self.messages.bytes())
    }

    /// The code that runs first: it works out the constants and calls `main`.
    fn start(&mut self) -> function::Code {
        let program = self.program;
        let mut builder = Builder::empty(self, 0);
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
