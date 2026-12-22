//! The text of a document, and places in it as an editor counts them.
//!
//! The compiler counts bytes of UTF-8. The protocol counts lines, and in a
//! line units of UTF-16: a letter such as `ż` is two bytes but one unit, and
//! an emoji is four bytes but two units. A line ends with `\n`, `\r\n` or a
//! lone `\r`.

use nawia_diagnostics::Span;
use serde_json::{Value, json};

/// A text with an index of where its lines start.
#[derive(Debug, Clone)]
pub(crate) struct Text {
    text: String,
    /// The offset of the first byte of each line. Never empty.
    line_starts: Vec<usize>,
}

impl Text {
    pub fn new(text: String) -> Self {
        let bytes = text.as_bytes();
        let mut line_starts = vec![0];
        for (at, &byte) in bytes.iter().enumerate() {
            let ends_line = match byte {
                b'\n' => true,
                // In `\r\n`, the line ends after the `\n`.
                b'\r' => bytes.get(at + 1) != Some(&b'\n'),
                _ => false,
            };
            if ends_line {
                line_starts.push(at + 1);
            }
        }
        Text { text, line_starts }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The line of a byte offset, and how many UTF-16 units stand before it
    /// in that line. An offset outside of the text, or inside of a
    /// character, is moved back to the nearest place that exists.
    pub fn position(&self, offset: usize) -> (usize, usize) {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        let line = self.line_starts.partition_point(|&start| start <= offset) - 1;
        let before = &self.text[self.line_starts[line]..offset];
        (line, before.chars().map(char::len_utf16).sum())
    }

    /// The byte offset of a place. A line behind the last one means the end
    /// of the text, and a place behind the end of a line means that end, as
    /// the protocol says. A place inside of a character means its start.
    pub fn offset(&self, line: usize, character: usize) -> usize {
        let Some(&start) = self.line_starts.get(line) else {
            return self.text.len();
        };
        let end = self.line_starts.get(line + 1).copied();
        let content = &self.text[start..end.unwrap_or(self.text.len())];
        let content = content.trim_end_matches(['\n', '\r']);
        let mut units = 0;
        for (at, c) in content.char_indices() {
            if units + c.len_utf16() > character {
                return start + at;
            }
            units += c.len_utf16();
        }
        start + content.len()
    }

    /// The byte offset of a `{ "line": 1, "character": 2 }`.
    pub fn offset_of(&self, position: &Value) -> usize {
        let number = |key: &str| position[key].as_u64().unwrap_or(0) as usize;
        self.offset(number("line"), number("character"))
    }

    pub fn position_json(&self, offset: usize) -> Value {
        let (line, character) = self.position(offset);
        json!({ "line": line, "character": character })
    }

    pub fn range(&self, span: Span) -> Value {
        json!({
            "start": self.position_json(span.start),
            "end": self.position_json(span.end.max(span.start)),
        })
    }

    /// Replaces the text between two places.
    pub fn change(&mut self, range: &Value, new: &str) {
        let start = self.offset_of(&range["start"]);
        let end = self.offset_of(&range["end"]).max(start);
        let mut text = std::mem::take(&mut self.text);
        text.replace_range(start..end, new);
        *self = Text::new(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_count_utf16_units() {
        // `ż` is 2 bytes and 1 unit, `💀` is 4 bytes and 2 units.
        let text = Text::new("aż💀b\r\nc\rd\n".to_string());
        assert_eq!(text.position(0), (0, 0));
        assert_eq!(text.position(1), (0, 1));
        assert_eq!(text.position(3), (0, 2));
        assert_eq!(text.position(7), (0, 4));
        assert_eq!(text.position(8), (0, 5));
        assert_eq!(text.position(10), (1, 0), "after `\\r\\n`");
        assert_eq!(text.position(12), (2, 0), "after a lone `\\r`");
        assert_eq!(text.position(14), (3, 0), "the end");
        assert_eq!(text.position(999), (3, 0), "far outside");
        assert_eq!(text.position(2), (0, 1), "inside of `ż`");
        assert_eq!(text.position(5), (0, 2), "inside of the emoji");
    }

    #[test]
    fn offsets_come_back_from_places() {
        let text = Text::new("aż💀b\r\nc\rd\n".to_string());
        for offset in [0, 1, 3, 7, 8, 10, 11, 12, 13, 14] {
            let (line, character) = text.position(offset);
            assert_eq!(text.offset(line, character), offset, "{line}:{character}");
        }
        assert_eq!(text.offset(0, 3), 3, "between the halves of the emoji");
        assert_eq!(text.offset(0, 99), 8, "behind the end of a line");
        assert_eq!(text.offset(1, 99), 11);
        assert_eq!(text.offset(99, 0), 14, "behind the last line");
        assert_eq!(Text::new(String::new()).offset(0, 5), 0);
    }

    #[test]
    fn a_change_replaces_a_range() {
        let mut text = Text::new("let a = \"💀\"\nlet b = 2\n".to_string());
        let range = json!({
            "start": { "line": 0, "character": 9 },
            "end": { "line": 1, "character": 5 },
        });
        text.change(&range, "ż\"\nvar c");
        assert_eq!(text.as_str(), "let a = \"ż\"\nvar c = 2\n");
        assert_eq!(text.position(text.as_str().len()), (2, 0));
    }
}
