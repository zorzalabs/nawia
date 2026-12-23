//! Panic messages that are ready except for the values in them.
//!
//! The compiler prepares the text of each message. The bytes below have a
//! meaning, and every other byte is text. They can't be in the text itself,
//! because messages show control characters as symbols.

use core::fmt::{self, Write};

/// The end of a message.
pub const END: u8 = 0;
/// Here goes the first number.
pub const FIRST: u8 = 1;
/// Here goes the second number.
pub const SECOND: u8 = 2;
/// Here goes another message, with the same values. The four bytes behind it
/// are its address. Many messages share lines, so each line is stored once.
pub const INCLUDE: u8 = 3;
/// Here goes the third number.
pub const THIRD: u8 = 4;
/// Here goes the third number minus one: the last index of an array with that
/// many items.
pub const LAST: u8 = 5;
/// Here goes the first line of the text that the program gave.
pub const TITLE: u8 = 6;
/// Here go the other lines of that text.
pub const REST: u8 = 7;
/// Here goes the text about the code that is underlined. It can be long, so
/// only its start is shown.
pub const LABEL: u8 = 8;

/// Here goes the Float.
pub const FLOAT: u8 = 9;

/// How many characters of a label are shown. The interpreter has the same
/// number.
const MAX_LABEL: usize = 60;

/// Takes the bytes of a message.
pub trait Sink: Write {
    /// Writes one byte of a text in UTF-8.
    fn byte(&mut self, byte: u8);
}

/// What goes into the gaps of a message.
#[derive(Default)]
pub struct Values<'t> {
    /// The numbers.
    pub numbers: [i64; 3],
    /// The Float.
    pub float: f64,
    /// The text that the program gave to `panic` or `expect`.
    pub message: &'t str,
    /// What to say about the underlined code.
    pub label: &'t str,
}

/// Which of the four messages for a text of the program fits: with or without
/// a first line, and with or without more lines.
pub fn variant(message: &str) -> u32 {
    let (title, rest) = message.split_once('\n').unwrap_or((message, ""));
    u32::from(title.is_empty()) + 2 * u32::from(rest.is_empty())
}

/// Which of the three messages about a length fits: for nothing, for one
/// item, or for more.
pub fn variant_of_length(length: i64) -> u32 {
    length.clamp(0, 2) as u32
}

/// Writes the message at `address`. `memory` reads one byte.
pub fn write(
    out: &mut impl Sink,
    memory: &impl Fn(u32) -> u8,
    address: u32,
    values: &Values,
) -> fmt::Result {
    let mut lines = Lines { out, spaces: 0 };
    fill(&mut lines, memory, address, values)
}

fn fill(
    out: &mut Lines<impl Sink>,
    memory: &impl Fn(u32) -> u8,
    mut address: u32,
    values: &Values,
) -> fmt::Result {
    let [first, second, third] = values.numbers;
    let message = values.message;
    let (title, rest) = message.split_once('\n').unwrap_or((message, ""));
    loop {
        let byte = memory(address);
        address += 1;
        match byte {
            END => return Ok(()),
            FIRST => write!(out, "{first}")?,
            SECOND => write!(out, "{second}")?,
            THIRD => write!(out, "{third}")?,
            LAST => write!(out, "{}", third - 1)?,
            #[cfg(not(small))]
            FLOAT => write!(out, "{:?}", values.float)?,
            INCLUDE => {
                let other = [0, 1, 2, 3].map(|i| memory(address + i));
                address += 4;
                fill(out, memory, u32::from_le_bytes(other), values)?;
            }
            TITLE => visible(out, title)?,
            REST => {
                for (number, line) in rest.split('\n').enumerate() {
                    if number > 0 {
                        out.write_str("\n  ")?;
                    }
                    visible(out, line)?;
                }
            }
            LABEL => {
                let label = values.label;
                match label.char_indices().nth(MAX_LABEL) {
                    Some((end, _)) => {
                        visible(out, &label[..end])?;
                        out.write_str("...")?;
                    }
                    None => visible(out, label)?,
                }
            }
            _ => out.byte(byte),
        }
    }
}

/// Leaves out the spaces at the end of each line, as the compiler does it in
/// its own messages.
struct Lines<'o, S> {
    out: &'o mut S,
    /// How many spaces wait for a character that comes after them.
    spaces: usize,
}

impl<S: Sink> Lines<'_, S> {
    fn byte(&mut self, byte: u8) {
        match byte {
            b' ' => self.spaces += 1,
            b'\n' => {
                self.spaces = 0;
                self.out.byte(byte);
            }
            _ => {
                for _ in 0..self.spaces {
                    self.out.byte(b' ');
                }
                self.spaces = 0;
                self.out.byte(byte);
            }
        }
    }
}

impl<S: Sink> Write for Lines<'_, S> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.bytes().for_each(|byte| self.byte(byte));
        Ok(())
    }
}

/// Writes text of the program so that it is safe and clear to print. Control
/// characters could mess up the terminal, and invisible ones could hide what
/// the text really says. The compiler does the same in `render.rs`, and tests
/// compare the two.
fn visible(out: &mut impl Write, text: &str) -> fmt::Result {
    for c in text.chars() {
        match c {
            '\t' => out.write_str("    ")?,
            // Unicode has a picture for each of these, such as ␛ for escape.
            '\0'..='\x1f' => out.write_char(char::from_u32(0x2400 + c as u32).unwrap_or(c))?,
            '\x7f' => out.write_char('␡')?,
            '\u{80}'..='\u{9f}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}' => out.write_char('\u{fffd}')?,
            _ => out.write_char(c)?,
        }
    }
    Ok(())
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

    fn written(memory: &[u8], address: u32, values: &Values) -> String {
        let mut out = Bytes(Vec::new());
        let read = |address: u32| memory[address as usize];
        write(&mut out, &read, address, values).expect("it can't fail");
        String::from_utf8(out.0).expect("text")
    }

    #[test]
    fn numbers_and_other_messages_are_filled_in() {
        let memory = b"\x01 + \x02 is \xc5\xbc\n\0big: \x03\0\0\0\0! \x04 \x05\0";
        let values = Values {
            numbers: [i64::MIN, 7, 3],
            ..Values::default()
        };
        let text = written(memory, 13, &values);
        assert_eq!(text, "big: -9223372036854775808 + 7 is ż\n! 3 2");
    }

    #[test]
    fn text_of_the_program() {
        let memory = b"panic: \x06\n  ^ this is \x08\n\n  \x07\n\0";
        let long = "ab".repeat(40);
        let values = Values {
            message: "no \u{1b}luck  \nfirst\tline \n\n  last ",
            label: &long,
            ..Values::default()
        };
        let text = written(memory, 0, &values);
        let label = format!("{}...", "ab".repeat(30));
        assert_eq!(
            text,
            format!("panic: no ␛luck\n  ^ this is {label}\n\n  first    line\n\n    last\n")
        );
    }

    #[test]
    fn which_message_fits() {
        assert_eq!(variant("a\nb"), 0);
        assert_eq!(variant("\nb"), 1);
        assert_eq!(variant("a"), 2);
        assert_eq!(variant("a\n"), 2);
        assert_eq!(variant(""), 3);
        assert_eq!([-1, 0, 1, 2, 9].map(variant_of_length), [0, 0, 1, 2, 2]);
    }
}
