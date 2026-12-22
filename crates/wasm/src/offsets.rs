//! Places in the text as a browser counts them.
//!
//! The compiler counts bytes of UTF-8. JavaScript Strings, and so the editor,
//! count units of UTF-16: a letter such as `ż` is two bytes but one unit, and
//! an emoji is four bytes but two units.

/// For each byte of a text, where it is in UTF-16 units.
pub(crate) struct Offsets {
    /// The place of each byte, and one more for the end. A byte inside of a
    /// character gets the place of the character's start.
    units: Vec<usize>,
}

impl Offsets {
    pub(crate) fn new(text: &str) -> Self {
        let mut units = Vec::with_capacity(text.len() + 1);
        let mut unit = 0;
        for c in text.chars() {
            units.extend(std::iter::repeat_n(unit, c.len_utf8()));
            unit += c.len_utf16();
        }
        units.push(unit);
        Offsets { units }
    }

    /// The place of a byte. One that lies behind the end counts as the end.
    pub(crate) fn utf16(&self, byte: usize) -> usize {
        let last = self.units.len() - 1;
        self.units[byte.min(last)]
    }
}
