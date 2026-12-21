//! The messages of panics, as bytes in the memory of the program.
//!
//! A compiled program doesn't have its source. So each place that can panic
//! gets its message now, made by the same code that the interpreter uses. Only
//! the numbers are missing. `crates/runtime/src/message.rs` puts them in, and
//! explains the format.

use std::collections::HashMap;

use nawia_diagnostics::{Color, Diagnostic, SourceFile, render};

const END: u8 = 0;
const INCLUDE: u8 = 3;

/// Lines with fewer bytes aren't worth sharing: to include one takes 5 bytes.
const MIN_SHARED: usize = 8;

/// Characters that stand for the values of a message until it is ready. Each
/// one becomes a byte that the runtime knows.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Marks {
    /// The three numbers.
    pub first: char,
    pub second: char,
    pub third: char,
    /// The third number minus one.
    pub last: char,
    /// The first line of a text of the program.
    pub title: char,
    /// Its other lines.
    pub rest: char,
    /// Text about the underlined code.
    pub label: char,
    /// A Float.
    pub float: char,
}

impl Marks {
    fn bytes(self) -> [(char, &'static str); 8] {
        [
            (self.first, "\u{1}"),
            (self.second, "\u{2}"),
            (self.third, "\u{4}"),
            (self.last, "\u{5}"),
            (self.title, "\u{6}"),
            (self.rest, "\u{7}"),
            (self.label, "\u{8}"),
            (self.float, "\u{9}"),
        ]
    }
}

pub(crate) struct Messages<'f> {
    file: &'f SourceFile,
    /// Where the bytes will be.
    start: u32,
    bytes: Vec<u8>,
    /// The address of each text that is already there.
    known: HashMap<Vec<u8>, u32>,
    pub marks: Marks,
}

impl<'f> Messages<'f> {
    pub fn new(file: &'f SourceFile, start: u32) -> Self {
        // Characters that mean nothing, and that the program doesn't use. They
        // would be confused with the values otherwise. A file with all of them
        // would need half a megabyte of nonsense, and only its messages would
        // look strange.
        let private = ('\u{e000}'..='\u{f8ff}').chain('\u{f0000}'..='\u{ffffd}');
        let is_used = |c: &char| file.text().contains(*c) || file.name().contains(*c);
        let mut free = private.filter(|c| !is_used(c));
        let mut next = |spare: char| free.next().unwrap_or(spare);
        Messages {
            file,
            start,
            bytes: Vec::new(),
            known: HashMap::new(),
            marks: Marks {
                first: next('\u{e000}'),
                second: next('\u{e001}'),
                third: next('\u{e002}'),
                last: next('\u{e003}'),
                title: next('\u{e004}'),
                rest: next('\u{e005}'),
                label: next('\u{e006}'),
                float: next('\u{e007}'),
            },
        }
    }

    /// Adds a message and gives back its address.
    pub fn add(&mut self, message: &Diagnostic) -> i32 {
        let mut text = render(self.file, message, Color::Off);
        for (mark, byte) in self.marks.bytes() {
            text = text.replace(mark, byte);
        }
        let mut bytes = Vec::new();
        for line in text.split_inclusive('\n') {
            // Lines such as the title, or the one with the code, are in many
            // messages.
            if line.len() >= MIN_SHARED {
                let mut line = line.as_bytes().to_vec();
                line.push(END);
                let address = self.store(line);
                bytes.push(INCLUDE);
                bytes.extend(address.to_le_bytes());
            } else {
                bytes.extend(line.as_bytes());
            }
        }
        bytes.push(END);
        self.store(bytes) as i32
    }

    /// Adds a list of messages, of which the runtime chooses one, and gives
    /// back its address.
    pub fn table(&mut self, messages: &[i32]) -> i32 {
        let bytes = messages.iter().flat_map(|address| address.to_le_bytes());
        self.store(bytes.collect()) as i32
    }

    /// Adds the bytes of a String of the program. Gives back the address and
    /// the length.
    pub fn text(&mut self, text: &str) -> (i32, i32) {
        (
            self.store(text.as_bytes().to_vec()) as i32,
            text.len() as i32,
        )
    }

    fn store(&mut self, bytes: Vec<u8>) -> u32 {
        let next = self.start + self.bytes.len() as u32;
        *self.known.entry(bytes).or_insert_with_key(|bytes| {
            self.bytes.extend(bytes);
            next
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
