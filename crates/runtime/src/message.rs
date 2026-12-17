//! Panic messages that are ready except for the numbers in them.
//!
//! The compiler prepares the text of each message. These bytes have a meaning,
//! and every other byte is text. They can't be in the text itself, because
//! messages show control characters as symbols.

use core::fmt::{self, Write};

/// The end of a message.
pub const END: u8 = 0;
/// Here goes the first number.
pub const FIRST: u8 = 1;
/// Here goes the second number.
pub const SECOND: u8 = 2;
/// Here goes another message, with the same numbers. The four bytes behind it
/// are its address. Many messages share lines, so each line is stored once.
pub const INCLUDE: u8 = 3;

/// Takes the bytes of a message.
pub trait Sink: Write {
    /// Writes one byte of a text in UTF-8.
    fn byte(&mut self, byte: u8);
}

/// Writes the message at `address`. `memory` reads one byte.
pub fn write(
    out: &mut impl Sink,
    memory: &impl Fn(u32) -> u8,
    mut address: u32,
    numbers: [i64; 2],
) -> fmt::Result {
    loop {
        let byte = memory(address);
        address += 1;
        match byte {
            END => return Ok(()),
            FIRST => write!(out, "{}", numbers[0])?,
            SECOND => write!(out, "{}", numbers[1])?,
            INCLUDE => {
                let other = [0, 1, 2, 3].map(|i| memory(address + i));
                address += 4;
                write(out, memory, u32::from_le_bytes(other), numbers)?;
            }
            _ => out.byte(byte),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bytes(Vec<u8>);

    impl Write for Bytes {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            self.0.extend(text.bytes());
            Ok(())
        }
    }

    impl Sink for Bytes {
        fn byte(&mut self, byte: u8) {
            self.0.push(byte);
        }
    }

    #[test]
    fn numbers_and_other_messages_are_filled_in() {
        let memory = b"\x01 + \x02 is \xc5\xbc\n\0big: \x03\0\0\0\0!\0";
        let mut out = Bytes(Vec::new());
        let read = |address: u32| memory[address as usize];
        write(&mut out, &read, 13, [i64::MIN, 7]).expect("it can't fail");
        let text = String::from_utf8(out.0).expect("text");
        assert_eq!(text, "big: -9223372036854775808 + 7 is ż\n!");
    }
}
