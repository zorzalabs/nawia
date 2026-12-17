//! The messages of panics, as bytes in the memory of the program.
//!
//! A compiled program doesn't have its source. So each place that can panic
//! gets its message now, made by the same code that the interpreter uses. Only
//! the numbers are missing. `crates/runtime/src/message.rs` puts them in, and
//! explains the format.

use std::collections::HashMap;

use nawia_diagnostics::{Color, Diagnostic, SourceFile, render};

const END: u8 = 0;
const FIRST: &str = "\u{1}";
const SECOND: &str = "\u{2}";
const INCLUDE: u8 = 3;

/// Lines with fewer bytes aren't worth sharing: to include one takes 5 bytes.
const MIN_SHARED: usize = 8;

pub(crate) struct Messages<'f> {
    file: &'f SourceFile,
    /// Where the bytes will be.
    start: u32,
    bytes: Vec<u8>,
    /// The address of each text that is already there.
    known: HashMap<Vec<u8>, u32>,
    /// Stand for the two numbers until the message is ready.
    pub first: char,
    pub second: char,
}

impl<'f> Messages<'f> {
    pub fn new(file: &'f SourceFile, start: u32) -> Self {
        // Characters that mean nothing, and that the program doesn't use. They
        // would be confused with the numbers otherwise. A file with all of them
        // would need half a megabyte of nonsense, and only its messages would
        // look strange.
        let private = ('\u{e000}'..='\u{f8ff}').chain('\u{f0000}'..='\u{ffffd}');
        let is_used = |c: &char| file.text().contains(*c) || file.name().contains(*c);
        let mut free = private.filter(|c| !is_used(c));
        Messages {
            file,
            start,
            bytes: Vec::new(),
            known: HashMap::new(),
            first: free.next().unwrap_or('\u{e000}'),
            second: free.next().unwrap_or('\u{e001}'),
        }
    }

    /// Adds a message and gives back its address.
    pub fn add(&mut self, message: &Diagnostic) -> i32 {
        let text = render(self.file, message, Color::Off);
        let mut bytes = Vec::new();
        let text = text.replace(self.first, FIRST).replace(self.second, SECOND);
        for line in text.split_inclusive('\n') {
            // Lines such as the title, or the one with the code, are in many
            // messages.
            if line.len() >= MIN_SHARED {
                let address = self.store(line.into());
                bytes.push(INCLUDE);
                bytes.extend(address.to_le_bytes());
            } else {
                bytes.extend(line.as_bytes());
            }
        }
        self.store(bytes) as i32
    }

    fn store(&mut self, mut text: Vec<u8>) -> u32 {
        text.push(END);
        let next = self.start + self.bytes.len() as u32;
        *self.known.entry(text).or_insert_with_key(|text| {
            self.bytes.extend(text);
            next
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
