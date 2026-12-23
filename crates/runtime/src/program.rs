//! The functions that compiled programs call. `crates/codegen/src/runtime.rs`
//! has a list of them too.
//!
//! The addresses in the parameters are those of messages, see
//! [`message`](crate::message).

use core::fmt::{self, Write};

use crate::message::Values;
use crate::wasi::{ERRORS, OUTPUT, Writer, exit, write_all};
use crate::{maths, message};

/// The exit code of a panic.
const PANIC: u32 = 101;
/// The exit code if `main` returns an error.
const FAILED: u32 = 1;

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
///
/// The code that finds those digits is more than half of the runtime. So
/// there is a small build without the three functions that write a Float as
/// text, for the programs that never do.
#[cfg(not(small))]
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

/// Reads one byte of the memory.
fn memory(address: u32) -> u8 {
    // SAFETY: the compiler puts all messages into the memory, and each one has
    // an end.
    unsafe { *(address as *const u8) }
}

/// The text that the program put into its memory.
fn text<'t>(start: *const u8, length: usize) -> &'t str {
    // SAFETY: the program copies a whole String to this place before the call,
    // and Strings are UTF-8.
    unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(start, length)) }
}

fn stop(address: u32, values: &Values) -> ! {
    let mut out = Writer::new(ERRORS);
    let _ = message::write(&mut out, &memory, address, values);
    out.flush();
    exit(PANIC)
}

/// One of the messages in the list at `table`.
fn choice(table: u32, number: u32) -> u32 {
    let at = table + 4 * number;
    u32::from_le_bytes([0, 1, 2, 3].map(|i| memory(at + i)))
}

/// Stops the program with a message.
#[unsafe(no_mangle)]
extern "C" fn panic(address: u32, a: i64, b: i64) -> ! {
    let numbers = [a, b, 0];
    stop(
        address,
        &Values {
            numbers,
            ..Values::default()
        },
    )
}

/// Stops the program with a message that shows a Float.
#[cfg(not(small))]
#[unsafe(no_mangle)]
extern "C" fn panic_float(address: u32, value: f64) -> ! {
    stop(
        address,
        &Values {
            float: value,
            ..Values::default()
        },
    )
}

/// Stops the program with a message about something that has `length` items.
/// `table` lists three messages: for nothing, for one item, and for more.
#[unsafe(no_mangle)]
extern "C" fn panic_length(table: u32, a: i64, b: i64, length: i64) -> ! {
    let numbers = [a, b, length];
    stop(
        choice(table, message::variant_of_length(length)),
        &Values {
            numbers,
            ..Values::default()
        },
    )
}

/// Stops the program with a text of its own. `table` lists four messages, see
/// [`message::variant`].
#[unsafe(no_mangle)]
extern "C" fn panic_text(
    table: u32,
    message: *const u8,
    message_length: usize,
    label: *const u8,
    label_length: usize,
) -> ! {
    let message = text(message, message_length);
    let values = Values {
        message,
        label: text(label, label_length),
        ..Values::default()
    };
    stop(choice(table, message::variant(message)), &values)
}

/// Writes text to standard output.
#[unsafe(no_mangle)]
extern "C" fn write_text(start: *const u8, length: usize) {
    write_all(OUTPUT, text(start, length).as_bytes());
}

/// `main` returned an error, and this is its text.
#[unsafe(no_mangle)]
extern "C" fn fail(start: *const u8, length: usize) -> ! {
    write_all(ERRORS, b"error: ");
    write_all(ERRORS, text(start, length).as_bytes());
    write_all(ERRORS, b"\n");
    exit(FAILED)
}

/// Writes text into the memory of the program, and counts its bytes.
#[cfg(not(small))]
struct Cursor {
    at: *mut u8,
    length: usize,
}

#[cfg(not(small))]
impl Write for Cursor {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        // SAFETY: the program keeps room for the text of one number.
        unsafe {
            core::ptr::copy_nonoverlapping(text.as_ptr(), self.at.add(self.length), text.len())
        };
        self.length += text.len();
        Ok(())
    }
}

/// See [`print_float`].
#[cfg(not(small))]
#[unsafe(no_mangle)]
extern "C" fn float_text(value: f64, at: *mut u8) -> usize {
    let mut out = Cursor { at, length: 0 };
    let _ = write!(out, "{value:?}");
    out.length
}

#[unsafe(no_mangle)]
extern "C" fn is_int(start: *const u8, length: usize) -> bool {
    text(start, length).parse::<i64>().is_ok()
}

/// The number in a text for which [`is_int`] is true.
#[unsafe(no_mangle)]
extern "C" fn parse_int(start: *const u8, length: usize) -> i64 {
    text(start, length).parse().unwrap_or(0)
}

/// The number in a text, or NaN if it isn't one. No text gives NaN as its
/// number.
///
/// To read a Float takes 20 KB of code and tables. So there is a build of
/// its own for the big things, and only programs that need one of them get
/// it. See `full` below.
#[cfg(full)]
#[unsafe(no_mangle)]
extern "C" fn parse_float(start: *const u8, length: usize) -> f64 {
    maths::parse_float(text(start, length)).unwrap_or(f64::NAN)
}

/// The things that only the big runtime has: maths that takes many steps,
/// and text that needs the tables of Unicode.
///
/// The maths comes from the `libm` crate, which the interpreter uses too. So
/// both give the same digits, on every machine and in every engine.
#[cfg(full)]
mod full {
    use core::fmt::Write;

    use super::{Cursor, text};

    #[unsafe(no_mangle)]
    extern "C" fn float_pow(a: f64, b: f64) -> f64 {
        libm::pow(a, b)
    }

    #[unsafe(no_mangle)]
    extern "C" fn float_exp(a: f64) -> f64 {
        libm::exp(a)
    }

    #[unsafe(no_mangle)]
    extern "C" fn float_ln(a: f64) -> f64 {
        libm::log(a)
    }

    #[unsafe(no_mangle)]
    extern "C" fn float_sin(a: f64) -> f64 {
        libm::sin(a)
    }

    #[unsafe(no_mangle)]
    extern "C" fn float_cos(a: f64) -> f64 {
        libm::cos(a)
    }

    #[unsafe(no_mangle)]
    extern "C" fn float_tan(a: f64) -> f64 {
        libm::tan(a)
    }

    #[unsafe(no_mangle)]
    extern "C" fn float_atan2(a: f64, b: f64) -> f64 {
        libm::atan2(a, b)
    }

    /// Writes a Float with this many digits behind the point, and gives back
    /// the length. The biggest Float has 309 digits before the point, and
    /// the program asks for up to 100 behind it.
    #[unsafe(no_mangle)]
    extern "C" fn fixed_text(value: f64, digits: usize, at: *mut u8) -> usize {
        let mut out = Cursor { at, length: 0 };
        let _ = write!(out, "{value:.digits$}");
        out.length
    }

    /// Writes a text in upper case, and gives back the length. One character
    /// can become three, and none of those needs more bytes than it did, so
    /// the result is at most three times as long.
    #[unsafe(no_mangle)]
    extern "C" fn upper_text(start: *const u8, length: usize, at: *mut u8) -> usize {
        let mut out = Cursor { at, length: 0 };
        for c in text(start, length).chars().flat_map(char::to_uppercase) {
            let _ = out.write_char(c);
        }
        out.length
    }

    /// The same in lower case.
    #[unsafe(no_mangle)]
    extern "C" fn lower_text(start: *const u8, length: usize, at: *mut u8) -> usize {
        let mut out = Cursor { at, length: 0 };
        for c in text(start, length).chars().flat_map(char::to_lowercase) {
            let _ = out.write_char(c);
        }
        out.length
    }
}

/// Where a text starts and ends without the white space around it. The
/// result holds the start in its upper half and the end in its lower half,
/// both counted in bytes from the start of the text.
#[unsafe(no_mangle)]
extern "C" fn trim_text(start: *const u8, length: usize) -> u64 {
    let all = text(start, length);
    let from = length - all.trim_start().len();
    let to = all.trim_end().len().max(from);
    ((from as u64) << 32) | to as u64
}

/// The absolute value. Only the smallest Int has none.
#[unsafe(no_mangle)]
extern "C" fn int_abs(a: i64, too_big: u32) -> i64 {
    match a.checked_abs() {
        Some(result) => result,
        None => panic(too_big, a, 0),
    }
}

#[unsafe(no_mangle)]
extern "C" fn int_pow(a: i64, b: i64, negative: u32, too_big: u32, too_small: u32) -> i64 {
    if b < 0 {
        panic(negative, a, b)
    }
    match maths::power(a, b) {
        Some(result) => result,
        None if maths::is_power_positive(a, b) => panic(too_big, a, b),
        None => panic(too_small, a, b),
    }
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
