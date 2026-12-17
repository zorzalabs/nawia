//! The functions that compiled programs call. `crates/codegen/src/runtime.rs`
//! has a list of them too.
//!
//! The addresses in the parameters are those of messages, see
//! [`message`](crate::message).

use core::fmt::{self, Write};

use crate::wasi::{ERRORS, OUTPUT, Writer, exit};
use crate::{maths, message};

/// The exit code of a panic.
const PANIC: u32 = 101;

/// The compiler doesn't make programs that get here.
#[panic_handler]
fn broken(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

fn print(value: fmt::Arguments) {
    let mut out = Writer::new(OUTPUT);
    let _ = out.write_fmt(value);
    out.flush();
}

#[unsafe(no_mangle)]
extern "C" fn print_int(value: i64) {
    print(format_args!("{value}\n"));
}

/// `{:?}` gives the fewest digits that make the same number again, and the text
/// always looks like a Float. The interpreter does the same.
#[unsafe(no_mangle)]
extern "C" fn print_float(value: f64) {
    print(format_args!("{value:?}\n"));
}

#[unsafe(no_mangle)]
extern "C" fn print_bool(value: bool) {
    let text = if value { "true" } else { "false" };
    print(format_args!("{text}\n"));
}

#[unsafe(no_mangle)]
extern "C" fn print_unit() {
    print(format_args!("()\n"));
}

/// Stops the program with a message.
#[unsafe(no_mangle)]
extern "C" fn panic(address: u32, a: i64, b: i64) -> ! {
    // SAFETY: the compiler puts all messages into the memory, and each one has
    // an end.
    let memory = |address: u32| unsafe { *(address as *const u8) };
    let mut out = Writer::new(ERRORS);
    let _ = message::write(&mut out, &memory, address, [a, b]);
    out.flush();
    exit(PANIC)
}

#[unsafe(no_mangle)]
extern "C" fn multiply(a: i64, b: i64, too_big: u32, too_small: u32) -> i64 {
    match maths::multiply(a, b) {
        Some(result) => result,
        None if maths::is_product_positive(a, b) => panic(too_big, a, b),
        None => panic(too_small, a, b),
    }
}

#[unsafe(no_mangle)]
extern "C" fn divide(a: i64, b: i64, by_zero: u32, too_big: u32) -> i64 {
    match a.checked_div(b) {
        Some(result) => result,
        None if b == 0 => panic(by_zero, a, b),
        None => panic(too_big, a, b),
    }
}

#[unsafe(no_mangle)]
extern "C" fn remainder(a: i64, b: i64, by_zero: u32) -> i64 {
    match b {
        0 => panic(by_zero, a, b),
        // Rust calls the smallest number % -1 an overflow. It is 0.
        _ => a.wrapping_rem(b),
    }
}

/// WebAssembly has no instruction for this.
#[unsafe(no_mangle)]
extern "C" fn float_remainder(a: f64, b: f64) -> f64 {
    a % b
}
