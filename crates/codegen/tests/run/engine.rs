//! Runs a program in the interpreter and as compiled WebAssembly.

use std::ops::ControlFlow;
use std::sync::LazyLock;

use nawia_codegen::{Options, compile, compile_with};
use nawia_diagnostics::{Color, SourceFile, render};
use nawia_interp::{Ending, Host, STACK_PER_LEVEL, run};
use nawia_syntax::parse;
use nawia_types::check;
use nawia_types::tree::Program;
use wasmtime::{
    Caller, Config, Engine, Extern, Linker, Module, OptLevel, Store, StoreLimits,
    StoreLimitsBuilder,
};

/// The settings of the tests with random programs. `PROPTEST_CASES` gives
/// more cases for a long run.
///
/// A failing case is kept: proptest prints its seed and adds it to a file in
/// `tests/proptest-regressions`, and every later run tries the cases of that
/// file first. Commit the file, so the case stays a test. Making the program
/// smaller stops after a minute, so that a failure is shown soon.
pub fn random_programs(cases: u32) -> proptest::test_runner::Config {
    let asked = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|n| n.parse().ok());
    let mut config = proptest::test_runner::Config::with_cases(asked.unwrap_or(cases));
    if std::env::var_os("PROPTEST_MAX_SHRINK_TIME").is_none() {
        config.max_shrink_time = 60_000;
    }
    config
}

/// What can be seen of a program from outside.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub output: String,
    pub errors: String,
    pub code: i32,
}

/// Runs a program in both ways, and checks that nobody can see a difference.
pub fn both(source: &str) -> Seen {
    try_both(source).unwrap_or_else(|TooBig| panic!("{}\n{source}", TooBig.message()))
}

/// The same, but a program that needs more memory than the test engine has
/// gives `TooBig`, and the interpreter doesn't run. For random programs,
/// which can grow without a limit.
pub fn try_both(source: &str) -> Result<Seen, TooBig> {
    let file = SourceFile::new("test.nwa", source);
    let module = compile(&checked(&file), &file);
    let compiled = try_run(&module, Closed::Never)?.seen;
    let (interpreted, _) = interpret(&file);
    assert_eq!(compiled, interpreted, "compiled, interpreted\n{source}");
    Ok(compiled)
}

/// A compiled program needed more than `HEAP_LIMIT` bytes at one time. The
/// interpreter has no such limit, so there is nothing to compare.
#[derive(Debug)]
pub struct TooBig;

impl TooBig {
    pub fn message(&self) -> String {
        format!(
            "the program needs more than the {} MB of memory that the test engine gives it",
            HEAP_LIMIT >> 20
        )
    }
}

/// The largest room for keys that a map got while the program ran, as
/// WebAssembly. The output has to be the same as in the interpreter.
pub fn map_room(source: &str) -> u32 {
    let file = SourceFile::new("test.nwa", source);
    let options = Options { measure: true };
    let module = compile_with(&checked(&file), &file, options);
    let ran = try_run(&module.module, Closed::Never);
    let ran = ran.unwrap_or_else(|TooBig| panic!("{}\n{source}", TooBig.message()));
    let (interpreted, _) = interpret(&file);
    assert_eq!(ran.seen, interpreted, "compiled, interpreted\n{source}");
    ran.map_room.expect("the module measures")
}

/// How many objects a compiled program made for text to grow in. The output
/// has to be the same as in the interpreter.
pub fn texts(source: &str) -> u32 {
    let file = SourceFile::new("test.nwa", source);
    let options = Options { measure: true };
    let module = compile_with(&checked(&file), &file, options);
    let ran = try_run(&module.module, Closed::Never);
    let ran = ran.unwrap_or_else(|TooBig| panic!("{}\n{source}", TooBig.message()));
    let (interpreted, _) = interpret(&file);
    assert_eq!(ran.seen, interpreted, "compiled, interpreted\n{source}");
    ran.texts.expect("the module measures")
}

/// How many items a program copied because one side of a shared value
/// changed: as WebAssembly, and in the interpreter. The output has to be the
/// same.
pub fn copied(source: &str) -> (u64, u64) {
    let file = SourceFile::new("test.nwa", source);
    let options = Options { measure: true };
    let module = compile_with(&checked(&file), &file, options);
    let (compiled, count) = run_counting(&module.module, Closed::Never);
    let (interpreted, interpreted_count) = interpret(&file);
    assert_eq!(compiled, interpreted, "compiled, interpreted\n{source}");
    (count.expect("the module counts"), interpreted_count)
}

/// What a compiled program does, and how many items it copied. The
/// interpreter doesn't run, so this is for programs that would take it long.
pub fn copied_compiled(source: &str) -> (Seen, u64) {
    let file = SourceFile::new("test.nwa", source);
    let options = Options { measure: true };
    let module = compile_with(&checked(&file), &file, options);
    let (seen, count) = run_counting(&module.module, Closed::Never);
    (seen, count.expect("the module counts"))
}

/// The output of a program that comes to its end in both ways.
pub fn output(source: &str) -> String {
    let seen = both(source);
    assert_eq!((seen.errors.as_str(), seen.code), ("", 0), "{source}");
    seen.output
}

/// The message of a program that stops with a panic in both ways.
pub fn panic_message(source: &str) -> String {
    let seen = both(source);
    assert_eq!(seen.code, 101, "{source}");
    seen.errors
}

pub fn checked(file: &SourceFile) -> Program {
    let checked = check(
        file.text(),
        &parse(file.text()),
        nawia_types::Options::default(),
    );
    checked.program.unwrap_or_else(|| {
        let messages = checked.diagnostics.iter();
        let messages: Vec<_> = messages.map(|d| render(file, d, Color::Off)).collect();
        panic!("{}", messages.join("\n"))
    })
}

/// Enough for calls that are nested deeply, as in the command line tool.
const STACK: usize = 256 << 20;

struct Recorder(String);

impl Host for Recorder {
    fn print(&mut self, line: &str) -> ControlFlow<()> {
        self.0.push_str(line);
        self.0.push('\n');
        ControlFlow::Continue(())
    }

    fn max_depth(&self) -> usize {
        STACK / 2 / STACK_PER_LEVEL
    }
}

/// Does the same as `nawia run`. Also says how many items were copied.
fn interpret(file: &SourceFile) -> (Seen, u64) {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn_scoped(scope, || {
            let mut host = Recorder(String::new());
            let finished = run(checked(file), &mut host);
            let (errors, code) = match finished.ending {
                Ending::Done => (String::new(), 0),
                Ending::Failed(error) => (format!("error: {error}\n"), 1),
                Ending::Panic(panic) => (render(file, &panic, Color::Off), 101),
                Ending::Closed => unreachable!("this host takes everything"),
            };
            let seen = Seen {
                output: host.0,
                errors,
                code,
            };
            (seen, finished.copied)
        });
        let seen = thread.expect("a thread").join();
        seen.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// When writing starts to fail, and with which error of WASI.
#[derive(Clone, Copy)]
pub enum Closed {
    Never,
    After(usize, i32),
}

struct World {
    seen: Seen,
    closed: Closed,
    limits: StoreLimits,
}

/// How much memory a program may hold at one time, in bytes. A program that
/// makes more garbage than this only comes to its end if the engine frees
/// what nobody can reach any more.
const HEAP_LIMIT: usize = 32 << 20;

/// Stops a program that calls `proc_exit`.
#[derive(Debug)]
struct Exit;

impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("the program wants to stop")
    }
}

impl std::error::Error for Exit {}

/// The programs are short, so it isn't worth it to make them fast.
static ENGINE: LazyLock<Engine> = LazyLock::new(|| {
    let mut config = Config::new();
    config.cranelift_opt_level(OptLevel::None);
    Engine::new(&config).expect("an engine")
});

/// Runs a module with the two functions of WASI that it needs.
pub fn run_module(module: &[u8], closed: Closed) -> Seen {
    run_counting(module, closed).0
}

/// Also reads the counter of copied items, if the module has one.
pub fn run_counting(module: &[u8], closed: Closed) -> (Seen, Option<u64>) {
    let ran = try_run(module, closed).unwrap_or_else(|TooBig| panic!("{}", TooBig.message()));
    (ran.seen, ran.copied)
}

/// What a compiled program did, and what it measured if it was asked to.
pub struct Ran {
    pub seen: Seen,
    pub copied: Option<u64>,
    pub map_room: Option<u32>,
    pub texts: Option<u32>,
}

pub fn try_run(module: &[u8], closed: Closed) -> Result<Ran, TooBig> {
    wasmparser::validate(module).expect("the module should be valid");
    let module = Module::new(&ENGINE, module).expect("the module should load");
    let mut linker = Linker::new(&ENGINE);
    linker
        .func_wrap("wasi_snapshot_preview1", "fd_write", fd_write)
        .expect("a new function");
    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "proc_exit",
            |mut caller: Caller<World>, code: i32| -> wasmtime::Result<()> {
                caller.data_mut().seen.code = code;
                Err(wasmtime::Error::new(Exit))
            },
        )
        .expect("a new function");
    let mut store = Store::new(
        &ENGINE,
        World {
            seen: Seen {
                output: String::new(),
                errors: String::new(),
                code: 0,
            },
            closed,
            limits: StoreLimitsBuilder::new().memory_size(HEAP_LIMIT).build(),
        },
    );
    store.limiter(|world| &mut world.limits);
    let instance = linker.instantiate(&mut store, &module).expect("it starts");
    let start = instance.get_typed_func::<(), ()>(&mut store, "_start");
    let result = start.expect("a start").call(&mut store, ());
    match result {
        Err(error) if error.is::<wasmtime::GcHeapOutOfMemory<()>>() => return Err(TooBig),
        Err(error) if !error.is::<Exit>() => panic!("the engine stopped the program: {error:?}"),
        _ => {}
    }
    let copied = instance.get_global(&mut store, "copied");
    let copied = copied.and_then(|global| global.get(&mut store).i64());
    let room = instance.get_global(&mut store, "map_room");
    let room = room.and_then(|global| global.get(&mut store).i32());
    let texts = instance.get_global(&mut store, "texts");
    let texts = texts.and_then(|global| global.get(&mut store).i32());
    Ok(Ran {
        seen: store.into_data().seen,
        copied: copied.map(|count| count as u64),
        map_room: room.map(|room| room as u32),
        texts: texts.map(|texts| texts as u32),
    })
}

fn fd_write(mut caller: Caller<World>, file: i32, pieces: i32, count: i32, written: i32) -> i32 {
    let Some(Extern::Memory(memory)) = caller.get_export("memory") else {
        panic!("every program exports its memory");
    };
    let (memory, world) = memory.data_and_store_mut(&mut caller);
    if let (1, Closed::After(length, error)) = (file, world.closed)
        && world.seen.output.len() >= length
    {
        return error;
    }
    let number = |at: usize| {
        let bytes = memory[at..at + 4].try_into().expect("four bytes");
        u32::from_le_bytes(bytes) as usize
    };
    let mut total = 0;
    for piece in 0..count as usize {
        let at = pieces as usize + piece * 8;
        let (start, length) = (number(at), number(at + 4));
        let text = std::str::from_utf8(&memory[start..start + length]).expect("UTF-8");
        match file {
            1 => world.seen.output.push_str(text),
            2 => world.seen.errors.push_str(text),
            _ => panic!("there is no file {file}"),
        }
        total += length as u32;
    }
    let written = written as usize;
    memory[written..written + 4].copy_from_slice(&total.to_le_bytes());
    0
}
