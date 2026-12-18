//! Runs programs in the interpreter and as WebAssembly, and compares what they
//! do. The interpreter is right, unless the specification says otherwise.

/// Puts statements into `main`.
macro_rules! body {
    ($code:expr) => {
        &format!("fn main() {{\n{}\n}}\n", $code)
    };
}

mod control;
mod data;
mod engine;
mod missing;
mod module;
mod numbers;
mod panics;
mod random;
mod strings;
