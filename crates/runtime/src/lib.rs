//! The part of every compiled Nawia program that is written in Rust: text of
//! numbers, maths that needs more than one instruction, output and panics.
//!
//! `build.sh` compiles it to `crates/codegen/src/runtime.wasm`, and to a
//! smaller and a bigger file next to it. The compiler takes the smallest one
//! that a program can do with, and adds the functions of the program to it. There is no heap
//! here, so all memory behind `__heap_base` belongs to the program.
#![cfg_attr(target_arch = "wasm32", no_std)]

pub mod maths;
pub mod message;
#[cfg(target_arch = "wasm32")]
mod program;
#[cfg(target_arch = "wasm32")]
mod wasi;
