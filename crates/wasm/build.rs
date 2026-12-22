//! Gives the module for the browser a bigger stack. The interpreter, which
//! browsers without WebAssembly GC use, needs it for programs with deep calls.

fn main() {
    // The size is a setting of the linker for WebAssembly. Other linkers
    // don't know it, and the crate is also built for the tests.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo:rustc-link-arg-cdylib=-zstack-size={}", STACK_SIZE);
    }
}

/// 8 MB. The default is 1 MB.
const STACK_SIZE: usize = 8 << 20;
