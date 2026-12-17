//! The part of every compiled Nawia program that is written in Rust: text of
//! numbers, maths that needs more than one instruction, output and panics.
//!
//! `build.sh` compiles it to `crates/codegen/src/runtime.wasm`. The compiler
//! takes that file and adds the functions of a program to it. There is no heap
//! here, so all memory behind `__heap_base` belongs to the program.
#![cfg_attr(target_arch = "wasm32", no_std)]

pub mod maths;
pub mod message;
#[cfg(target_arch = "wasm32")]
mod program;
#[cfg(target_arch = "wasm32")]
mod wasi;
