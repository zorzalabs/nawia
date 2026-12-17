use crate::Span;

/// A source file, with an index of where its lines start.
#[derive(Debug, Clone)]
pub struct SourceFile {
    name: String,
    text: String,
    /// The offset of the first byte of each line. Never empty.
    line_starts: Vec<usize>,
}

/// A place in a file the way people say it. Both numbers start at 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// The line number.
    pub line: usize,
    /// The column, counted in Unicode code points.
    pub column: usize,
}

impl SourceFile {
    /// Stores the text and finds its lines. The name is only for messages.
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        SourceFile {
            name: name.into(),
            text,
            line_starts,
        }
    }

    /// The name shown in messages.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The whole text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text of a span. A span that doesn't fit the file gives "".
    pub fn slice(&self, span: Span) -> &str {
        self.text.get(span.start..span.end).unwrap_or("")
    }

    /// Where an offset is, for people.
    pub fn position(&self, offset: usize) -> Position {
        let offset = self.clamp(offset);
        let line = self.line_index(offset);
        Position {
            line: line + 1,
            column: self.text[self.line_starts[line]..offset].chars().count() + 1,
        }
    }

    /// The line an offset is on, counted from 0.
    pub(crate) fn line_index(&self, offset: usize) -> usize {
        self.line_starts.partition_point(|&start| start <= offset) - 1
    }

    /// The span of a line counted from 0, without its line ending.
    pub(crate) fn line_span(&self, line: usize) -> Span {
        let start = self.line_starts[line];
        let Some(next) = self.line_starts.get(line + 1) else {
            return Span::new(start, self.text.len());
        };
        let content = &self.text[start..next - 1];
        Span::new(
            start,
            start + content.strip_suffix('\r').unwrap_or(content).len(),
        )
    }

    /// Moves an offset back until it is inside the text and not in the middle
    /// of a character, so that a wrong span can never cause a crash.
    pub(crate) fn clamp(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_count_characters_and_not_bytes() {
        let file = SourceFile::new("a.nwa", "żó x\r\n\n💀y");
        let at = |offset| {
            let p = file.position(offset);
            (p.line, p.column)
        };
        assert_eq!(at(0), (1, 1));
        assert_eq!(at(5), (1, 4));
        assert_eq!(at(8), (2, 1));
        assert_eq!(at(13), (3, 2));
        assert_eq!(at(14), (3, 3), "the end of the file");
        assert_eq!(at(1), (1, 1), "inside a character");
        assert_eq!(at(999), (3, 3), "far outside the file");
    }

    #[test]
    fn lines_come_without_their_endings() {
        let file = SourceFile::new("a.nwa", "one\r\ntwo\n");
        let lines: Vec<_> = (0..3).map(|i| file.slice(file.line_span(i))).collect();
        assert_eq!(lines, ["one", "two", ""]);
    }
}
