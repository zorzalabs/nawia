//! `nawia run --wasm FILE`: compiles a program to WebAssembly and runs it in
//! the engine that is built in.
//!
//! A module from `nawia build` does the same in any engine, with one
//! exception: calls that are nested too deeply. The module doesn't count its
//! calls, because that would make every call slower. The engine notices when
//! its stack is full, and whoever runs the module has to turn that into a
//! message. This is the place that does it for the command line.

use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::process::ExitCode;

use nawia_codegen::{Compiled, Options, compile_with};
use nawia_diagnostics::Span;
use nawia_interp::panics;
use nawia_types::tree::Program;
use wasmtime::{Caller, Config, Engine, Extern, Linker, Module, Store, Trap, WasmBacktrace};

use crate::output::Output;
use crate::run::PANIC;
use crate::{FAILURE, STACK_SIZE, check_file, fail, show};

/// How much of the call stack the program may use. The rest is for the engine
/// and for everything around it.
const WASM_STACK: usize = STACK_SIZE / 4;

/// What WASI calls an error of a device, and a pipe that nobody reads.
const IO_ERROR: i32 = 29;
const CLOSED_PIPE: i32 = 64;

/// The program asked to stop with this exit code.
#[derive(Debug)]
struct Exit(i32);

impl fmt::Display for Exit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "the program ended with the code {}", self.0)
    }
}

impl std::error::Error for Exit {}

pub fn run(path: &OsString) -> ExitCode {
    let (file, checked) = match check_file(path) {
        Ok(checked) => checked,
        Err(message) => return fail(&message),
    };
    show(&file, &checked.diagnostics);
    let Some(program) = checked.program else {
        return ExitCode::from(FAILURE);
    };
    if !checked.diagnostics.is_empty() {
        // Between the warnings and what comes next.
        eprintln!();
    }
    let compiled = match compile_with(&program, &file, Options::default()) {
        Ok(compiled) => compiled,
        Err(missing) => {
            show(&file, &missing);
            return ExitCode::from(FAILURE);
        }
    };
    let (output, result) = start(&compiled, Output::new());
    // All output comes before a message about the ending.
    if let Some(code) = output.finish() {
        return code;
    }
    let error = match result {
        Ok(()) => return ExitCode::SUCCESS,
        Err(error) => error,
    };
    if let Some(Exit(code)) = error.downcast_ref() {
        // The program has already said why.
        return ExitCode::from(u8::try_from(*code).unwrap_or(PANIC));
    }
    if error.downcast_ref() == Some(&Trap::StackOverflow) {
        let function = innermost(&error, &compiled, &program);
        show(&file, &[panics::too_deep_in(function)]);
        return ExitCode::from(PANIC);
    }
    eprintln!("error: the WebAssembly engine stopped the program: {error}");
    ExitCode::from(PANIC)
}

/// Runs a module until it ends. Gives the output back, with what is still
/// waiting in it.
fn start(compiled: &Compiled, output: Output) -> (Output, wasmtime::Result<()>) {
    let mut config = Config::new();
    config.wasm_gc(true);
    config.wasm_function_references(true);
    // The engine wants this other limit to be at least as big, though
    // nothing here uses what it is for.
    config.async_stack_size(WASM_STACK);
    config.max_wasm_stack(WASM_STACK);
    let engine = match Engine::new(&config) {
        Ok(engine) => engine,
        Err(error) => return (output, Err(error)),
    };
    let mut store = Store::new(&engine, output);
    let result = call(&engine, &mut store, compiled);
    (store.into_data(), result)
}

fn call(engine: &Engine, store: &mut Store<Output>, compiled: &Compiled) -> wasmtime::Result<()> {
    let module = Module::new(engine, &compiled.module)?;
    let mut linker = Linker::new(engine);
    linker.func_wrap("wasi_snapshot_preview1", "fd_write", fd_write)?;
    linker.func_wrap(
        "wasi_snapshot_preview1",
        "proc_exit",
        |code: i32| -> wasmtime::Result<()> { Err(wasmtime::Error::new(Exit(code))) },
    )?;
    let instance = linker.instantiate(&mut *store, &module)?;
    let start = instance.get_typed_func::<(), ()>(&mut *store, "_start")?;
    start.call(store, ())
}

/// The function of the program that was running when the engine stopped it.
/// The engine lists the calls from the inside out. The innermost ones can be
/// functions that the compiler added, and those have no place in the program.
fn innermost(error: &wasmtime::Error, compiled: &Compiled, program: &Program) -> Span {
    let frames = error.downcast_ref::<WasmBacktrace>();
    let frames = frames.map(WasmBacktrace::frames).unwrap_or_default();
    let found = (frames.iter()).find_map(|frame| compiled.function(frame.func_index()));
    found.unwrap_or_else(|| {
        // Every program that runs has a `main`, and every call is inside it.
        let main = program.main.expect("a program without `main` doesn't run");
        program.functions[main.0].span
    })
}

/// What a module calls to write to standard output (file 1) or to standard
/// error (file 2). `pieces` is the address of `count` pairs of an address and
/// a length. The number of bytes that were written goes to the address
/// `written`. The result is 0, or the number of an error.
fn fd_write(
    mut caller: Caller<Output>,
    file: i32,
    pieces: i32,
    count: i32,
    written: i32,
) -> wasmtime::Result<i32> {
    let Some(Extern::Memory(memory)) = caller.get_export("memory") else {
        wasmtime::bail!("the module has no memory");
    };
    let (memory, output) = memory.data_and_store_mut(&mut caller);
    let outside = || wasmtime::Error::msg("the module gave an address outside of its memory");
    let number = |at: usize| -> wasmtime::Result<usize> {
        let bytes = memory.get(at..at.wrapping_add(4)).ok_or_else(outside)?;
        let bytes: [u8; 4] = bytes.try_into().map_err(|_| outside())?;
        Ok(u32::from_le_bytes(bytes) as usize)
    };
    let mut total: u32 = 0;
    for piece in 0..count as u32 as usize {
        let at = (pieces as u32 as usize).wrapping_add(piece * 8);
        let (start, length) = (number(at)?, number(at.wrapping_add(4))?);
        let bytes = memory.get(start..start.wrapping_add(length));
        let bytes = bytes.ok_or_else(outside)?;
        match file {
            1 => {
                output.write_bytes(bytes);
                if output.is_closed() {
                    return Ok(CLOSED_PIPE);
                }
                if output.is_broken() {
                    return Ok(IO_ERROR);
                }
            }
            _ => {
                // What the program printed so far comes first.
                output.flush();
                // There is no other place where a message could go.
                let _ = std::io::stderr().write_all(bytes);
            }
        }
        total = total.wrapping_add(length as u32);
    }
    let at = written as u32 as usize;
    let target = memory.get_mut(at..at.wrapping_add(4)).ok_or_else(outside)?;
    target.copy_from_slice(&total.to_le_bytes());
    Ok(0)
}
