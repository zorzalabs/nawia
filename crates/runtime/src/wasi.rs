//! Output and exit codes, through WASI preview 1.

use core::fmt;

use crate::message::Sink;

#[link(wasm_import_module = "wasi_snapshot_preview1")]
unsafe extern "C" {
    fn fd_write(file: u32, pieces: *const Piece, count: u32, written: *mut u32) -> u32;
    fn proc_exit(code: u32) -> !;
}

/// A piece of memory to write.
#[repr(C)]
struct Piece {
    start: *const u8,
    length: usize,
}

/// The number of standard output.
pub const OUTPUT: u32 = 1;
/// The number of standard error.
pub const ERRORS: u32 = 2;

/// WASI calls it `pipe`: nobody reads the output any more. Node says this, but
/// wasmtime 51 gives the same code for this and for a full disk. Then the
/// program says that it couldn't write, because lost output is worse than a
/// message too many.
const CLOSED: u32 = 64;

/// The exit code if the output can't be written, as for `nawia run`.
const FAILURE: u32 = 2;

/// Stops the program.
pub fn exit(code: u32) -> ! {
    // SAFETY: it only takes a number.
    unsafe { proc_exit(code) }
}

/// Collects text, so that a line is written at once. What is left over has to
/// be written with [`flush`](Writer::flush).
pub struct Writer {
    file: u32,
    buffer: [u8; 256],
    length: usize,
}

impl Writer {
    pub fn new(file: u32) -> Self {
        Writer {
            file,
            buffer: [0; 256],
            length: 0,
        }
    }

    pub fn flush(&mut self) {
        let mut rest = &self.buffer[..self.length];
        self.length = 0;
        while !rest.is_empty() {
            let piece = Piece {
                start: rest.as_ptr(),
                length: rest.len(),
            };
            let mut written = 0;
            // SAFETY: both pointers are to values that live until the end of
            // the call, and `piece` describes the bytes of `rest`.
            let error = unsafe { fd_write(self.file, &piece, 1, &mut written) };
            match error {
                0 => rest = rest.get(written as usize..).unwrap_or(&[]),
                // There is no other place where a message could go.
                _ if self.file == ERRORS => return,
                // Nobody wants to read the rest, as with `| head`.
                CLOSED => exit(0),
                _ => {
                    let mut errors = Writer::new(ERRORS);
                    let _ = fmt::Write::write_str(&mut errors, "error: can't write the output\n");
                    errors.flush();
                    exit(FAILURE)
                }
            }
        }
    }
}

impl Sink for Writer {
    fn byte(&mut self, byte: u8) {
        if self.length == self.buffer.len() {
            self.flush();
        }
        self.buffer[self.length] = byte;
        self.length += 1;
    }
}

impl fmt::Write for Writer {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.bytes().for_each(|byte| self.byte(byte));
        Ok(())
    }
}
