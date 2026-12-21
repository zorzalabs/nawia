//! Runs programs in the interpreter and as WebAssembly, and compares what they
//! do. The interpreter is right, unless the specification says otherwise.

/// Puts statements into `main`.
macro_rules! body {
    ($code:expr) => {
        &format!("fn main() {{\n{}\n}}\n", $code)
    };
}

mod aliasing;
mod arrays;
mod closures;
mod control;
mod copies;
mod data;
mod engine;
mod examples;
mod library;
mod maps;
mod module;
mod numbers;
mod options;
mod panics;
mod random;
mod strings;
