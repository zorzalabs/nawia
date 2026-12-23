//! Turns a typed tree into a WebAssembly module.
//!
//! The module uses WASI preview 1 for its output and its exit code, so it runs
//! with `wasmtime program.wasm`. See `docs/DESIGN.md` §6.

mod array_methods;
mod arrays;
mod closures;
mod data;
mod equality;
mod function;
mod helpers;
mod layout;
mod maps;
mod messages;
mod module;
mod number_methods;
mod operators;
mod options;
mod patterns;
mod places;
mod reach;
mod runtime;
mod string_methods;
mod string_pieces;
mod strings;
mod support;
mod text;

use std::collections::HashMap;

use nawia_diagnostics::{SourceFile, Span};
use nawia_types::tree::Program;
use nawia_types::{FunctionId, Type};

use function::Builder;
use helpers::Helper;
use layout::Layout;
use messages::Messages;
use module::Module;
use runtime::{Runtime, Size};

/// Makes a WebAssembly module out of a program. `file` is its source, which the
/// messages of panics show.
///
/// Not everything can be compiled yet. If the program uses something that
/// can't, the result is one message for each kind of thing.
pub fn compile(program: &Program, file: &SourceFile) -> Vec<u8> {
    compile_with(program, file, Options::default()).module
}

/// A program as WebAssembly, with what is known about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Compiled {
    /// The module.
    pub module: Vec<u8>,
    /// Where each function of the program is declared, by its number in the
    /// module. For a closure, this is its `fn`.
    places: HashMap<u32, Span>,
}

impl Compiled {
    /// Where the function with this number in the module is declared in the
    /// program. Engines give that number when they say where a program
    /// stopped. A closure counts as a function of the program. Functions that
    /// the compiler added have no place.
    pub fn function(&self, index: u32) -> Option<Span> {
        self.places.get(&index).copied()
    }

    /// Every function of the program with its number in the module, in no
    /// order. A host that can't ask later, such as a browser that runs the
    /// module in a worker, takes them along.
    pub fn functions(&self) -> impl Iterator<Item = (u32, Span)> + '_ {
        self.places.iter().map(|(&index, &span)| (index, span))
    }
}

/// What a module should have on top of the program.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Options {
    /// Measures what tests need to see and the output can't show. The module
    /// then has two globals. `copied` counts the items of arrays, maps and
    /// structs that are copied because one side of a shared value changes,
    /// as the interpreter does, to find copies that nobody needed.
    /// `map_room` is the most keys that the rows of any map had room for, to
    /// find maps that grow without need. `texts` counts the objects that were
    /// made for text to grow in, to see that they are used again.
    pub measure: bool,
}

/// Like [`compile`], with extras.
pub fn compile_with(program: &Program, file: &SourceFile, options: Options) -> Compiled {
    if support::needs_full_runtime(program) {
        return compile_on(program, file, options, Size::Full).expect("it lacks nothing");
    }
    // Most of the usual runtime is there to write Floats as text. A program
    // that never does gets the small one. Whether it does shows while its
    // code is written, and then that code is written once more.
    compile_on(program, file, options, Size::Small).unwrap_or_else(|| {
        compile_on(program, file, options, Size::Usual).expect("it can write Floats")
    })
}

/// Compiles a program on top of this runtime. Gives nothing if the program
/// needs something that the runtime doesn't have.
fn compile_on(
    program: &Program,
    file: &SourceFile,
    options: Options,
    size: Size,
) -> Option<Compiled> {
    let runtime = Runtime::load(size);
    let mut module = Module::new(&runtime);
    let copied = options.measure.then(|| {
        let global = module.global(wasm_encoder::ValType::I64);
        module.export_global("copied", global);
        global
    });
    let map_room = options.measure.then(|| {
        let global = module.global(wasm_encoder::ValType::I32);
        module.export_global("map_room", global);
        global
    });
    let texts = options.measure.then(|| {
        let global = module.global(wasm_encoder::ValType::I32);
        module.export_global("texts", global);
        global
    });
    let mut context = Context {
        program,
        messages: Messages::new(file, runtime.free_memory),
        module,
        layout: Layout::new(program, runtime.types),
        globals: Vec::new(),
        helpers: HashMap::new(),
        literals: Vec::new(),
        literal_globals: HashMap::new(),
        lends: Vec::new(),
        copied,
        map_room,
        texts,
        spare_texts: None,
        site: None,
        places: Vec::new(),
        runtime,
    };
    let module = context.program();
    if context.runtime.lacks_floats.get() {
        return None;
    }
    Some(Compiled {
        module,
        places: context.places.into_iter().collect(),
    })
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
    /// The Strings that are written in the program: for each one its global,
    /// and where its bytes are in the memory.
    literals: Vec<(u32, i32, i32)>,
    literal_globals: HashMap<String, u32>,
    /// For each function and each of its parameters, whether the function
    /// only borrows it. See `reach::gives_back`.
    lends: Vec<Vec<bool>>,
    /// The global that counts copied items, if somebody asked for it.
    copied: Option<u32>,
    /// The global with the largest room of a map, if somebody asked for it.
    map_room: Option<u32>,
    /// The global that counts the objects for growing text, if somebody
    /// asked for it.
    texts: Option<u32>,
    /// The globals for the objects for growing text that wait for their next
    /// use, if the program builds text: the first one of the list, and how
    /// many there are.
    spare_texts: Option<(u32, u32)>,
    /// The global that says where the last call of a function value was, if
    /// the program needs it.
    site: Option<u32>,
    /// Where the functions and closures of the program are declared, by
    /// their numbers in the module.
    places: Vec<(u32, Span)>,
}

impl<'p> Context<'p> {
    fn program(&mut self) -> Vec<u8> {
        let program = self.program;
        for function in &program.functions {
            let params = function.params.iter();
            let lends = params.map(|&param| !reach::gives_back(function, param));
            self.lends.push(lends.collect());
        }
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
            let index = self.module.declare(&function.name, ty);
            self.places.push((index, function.span));
        }
        for (number, function) in program.functions.iter().enumerate() {
            let mut builder = Builder::new(self, function);
            builder.borrow_params(FunctionId(number));
            let code = builder.function(function);
            self.module.define(self.index(FunctionId(number)), code);
        }
        let ty = self.layout.signature((Vec::new(), None));
        let index = self.module.declare("_start", ty);
        let literals = self.module.declare("make the Strings", ty);
        let start = self.start(literals);
        self.module.define(index, start);
        // Only now are all of them known.
        let literals_code = self.make_literals();
        self.module.define(literals, literals_code);
        let types = self.layout.section();
        self.module
            .finish(&self.runtime, &types, index, self.messages.bytes())
    }

    /// The code that runs first: it works out the constants and calls `main`.
    fn start(&mut self, literals: u32) -> function::Code {
        let program = self.program;
        let mut builder = Builder::empty(self, 0);
        builder.add(wasm_encoder::Instruction::Call(literals));
        for id in &program.constant_order {
            builder.constant(*id, &program.constants[id.0].value);
        }
        if let Some(main) = program.main {
            builder.call(main);
            builder.end_of_main(&program.functions[main.0].result);
        }
        builder.finish()
    }

    /// The global that holds a String which is written in the program. The
    /// same text is made only once.
    fn literal(&mut self, text: &str) -> u32 {
        if let Some(&global) = self.literal_globals.get(text) {
            return global;
        }
        let global = self.module.global(layout::reference(self.layout.string));
        let (address, length) = self.messages.text(text);
        self.literals.push((global, address, length));
        self.literal_globals.insert(text.to_string(), global);
        global
    }

    /// The code that makes the Strings which are written in the program, out
    /// of their bytes in the memory.
    fn make_literals(&mut self) -> function::Code {
        use wasm_encoder::Instruction as I;
        let from_memory = self.helper(Helper::FromMemory);
        let literals = std::mem::take(&mut self.literals);
        let mut builder = Builder::empty(self, 0);
        for (global, address, length) in literals {
            builder.add_all([I::I32Const(address), I::I32Const(length)]);
            builder.add_all([I::Call(from_memory), I::GlobalSet(global)]);
        }
        builder.finish()
    }

    /// The global for the place of the last call of a function value that
    /// could be `panic`. It holds the address of the messages for that place.
    fn site(&mut self) -> u32 {
        match self.site {
            Some(site) => site,
            None => *self
                .site
                .insert(self.module.global(wasm_encoder::ValType::I32)),
        }
    }

    /// The globals for the objects for growing text that nobody uses right
    /// now: the one that was used last, which knows the one before it, and
    /// how many there are.
    fn spare_texts(&mut self) -> (u32, u32) {
        match self.spare_texts {
            Some(spare) => spare,
            None => {
                let first = self.module.global(layout::reference(self.layout.text));
                let count = self.module.global(wasm_encoder::ValType::I32);
                *self.spare_texts.insert((first, count))
            }
        }
    }

    /// What a variant of an enum, an `Option` or a `Result` is called.
    fn variant_name(&self, ty: &Type, index: usize) -> String {
        let name = match (ty, index) {
            (Type::Option(_), 0) => "Some",
            (Type::Option(_), _) => "None",
            (Type::Result(..), 0) => "Ok",
            (Type::Result(..), _) => "Err",
            (Type::Enum(id), _) => &self.program.enums[id.0].variants[index].name,
            _ => unreachable!("only these types have variants"),
        };
        name.to_string()
    }

    /// What a type is called, for the names of functions.
    fn type_name(&self, ty: &Type) -> String {
        match ty {
            Type::Int => "Int".to_string(),
            Type::Float => "Float".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::String => "String".to_string(),
            Type::Unit => "Unit".to_string(),
            Type::Array(item) => format!("Array<{}>", self.type_name(item)),
            Type::Option(value) => format!("Option<{}>", self.type_name(value)),
            Type::Map(key, value) => {
                format!("Map<{}, {}>", self.type_name(key), self.type_name(value))
            }
            Type::MapEntry(key, value) => {
                format!(
                    "MapEntry<{}, {}>",
                    self.type_name(key),
                    self.type_name(value)
                )
            }
            Type::Result(value, error) => {
                format!(
                    "Result<{}, {}>",
                    self.type_name(value),
                    self.type_name(error)
                )
            }
            Type::Function(params, result) => {
                let params: Vec<String> = params.iter().map(|ty| self.type_name(ty)).collect();
                format!("fn({}) -> {}", params.join(", "), self.type_name(result))
            }
            Type::Struct(id) => self.program.structs[id.0].name.clone(),
            Type::Enum(id) => self.program.enums[id.0].name.clone(),
            Type::Never | Type::Unknown(_) | Type::Error => "Never".to_string(),
        }
    }

    /// The number of a function of the program in the module.
    fn index(&self, function: FunctionId) -> u32 {
        self.runtime.functions + function.0 as u32
    }
}
