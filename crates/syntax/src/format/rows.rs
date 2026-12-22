//! Rows: things that can stand below each other, such as the statements of a
//! block or the items of a list, and the comments between them.
//!
//! The tree has no comments. They are a list on the side, in the order of
//! the file. Wherever things stand in rows, the comments around each row are
//! taken from that list and attached to it:
//!
//! - a comment on lines of its own, above a row, stays above it
//! - a comment at the end of a row's last line stays at that end
//! - a comment in the middle of a row, where code follows it on the next
//!   line, has no place of its own, so it moves above the row
//!
//! Every comment is in the span of some row, at the latest in that of its
//! declaration, so none gets lost.

use nawia_diagnostics::Span;

use super::doc::Doc;
use super::{Formatter, concat};

/// A comment on a line of its own.
pub(super) struct Note {
    pub text: String,
    /// Whether an empty line stands before it.
    pub blank: bool,
}

pub(super) struct Row {
    /// The comments above it.
    pub leading: Vec<Note>,
    /// Whether an empty line stands right before it.
    pub blank: bool,
    pub doc: Doc,
    /// The comment at the end of its last line.
    pub trailing: Option<String>,
}

pub(super) struct Rows {
    pub rows: Vec<Row>,
    /// Comments after the last row.
    pub dangling: Vec<Note>,
}

impl Rows {
    pub(super) fn has_comments(&self) -> bool {
        !self.dangling.is_empty()
            || (self.rows.iter()).any(|row| !row.leading.is_empty() || row.trailing.is_some())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.dangling.is_empty()
    }
}

impl Formatter<'_> {
    /// Builds a row for each item, with the comments between `start` and
    /// `end`, which are the offsets just inside of the brackets around them.
    pub(super) fn rows<T>(
        &mut self,
        start: usize,
        end: usize,
        items: &[T],
        span: impl Fn(&T) -> Span,
        mut build: impl FnMut(&mut Self, &T) -> Doc,
    ) -> Rows {
        let mut rows = Vec::new();
        // Where the thing before ends. Nothing stands before the first one,
        // so it never has an empty line above it.
        let mut before = None;
        for item in items {
            let span = span(item);
            let mut leading = self.notes(&mut before, start, span.start);
            let mut blank = before.is_some_and(|before| self.has_gap(before, span.start));
            let doc = build(self, item);
            // What is left inside of it has no row of its own further in. It
            // moves above the row, and takes the row's empty line with it.
            for text in self.take(span.start, span.end) {
                leading.push(Note { text, blank });
                blank = false;
            }
            before = Some(span.end);
            let trailing = self.trailing(span.end);
            if let Some((_, comment_end)) = trailing {
                before = Some(comment_end);
            }
            rows.push(Row {
                leading,
                blank,
                doc,
                trailing: trailing.map(|(index, _)| self.comment(index)),
            });
        }
        let dangling = self.notes(&mut before, start, end);
        Rows { rows, dangling }
    }

    /// Takes the comments up to `end` that are still free. `before` is where
    /// the last row or comment ended.
    fn notes(&mut self, before: &mut Option<usize>, start: usize, end: usize) -> Vec<Note> {
        let mut notes = Vec::new();
        for index in self.free(before.unwrap_or(start), end) {
            let span = self.comments[index].span;
            let blank = before.is_some_and(|before| self.has_gap(before, span.start));
            self.taken[index] = true;
            notes.push(Note {
                text: self.comment(index),
                blank,
            });
            *before = Some(span.end);
        }
        notes
    }

    /// Takes the free comments that start in `start..end`.
    fn take(&mut self, start: usize, end: usize) -> Vec<String> {
        let free = self.free(start, end);
        for &index in &free {
            self.taken[index] = true;
        }
        free.into_iter().map(|index| self.comment(index)).collect()
    }

    /// The free comments that start in `start..end`.
    fn free(&self, start: usize, end: usize) -> Vec<usize> {
        let first = self.comments.partition_point(|c| c.span.start < start);
        (first..self.comments.len())
            .take_while(|&index| self.comments[index].span.start < end)
            .filter(|&index| !self.taken[index])
            .collect()
    }

    /// Takes the comment that follows `end` on the same line, with nothing
    /// but a comma in between. Returns its index and its own end.
    fn trailing(&mut self, end: usize) -> Option<(usize, usize)> {
        let index = self.comments.partition_point(|c| c.span.start < end);
        let span = self.comments.get(index)?.span;
        let between = self.source.get(end..span.start)?;
        let is_same_line = between.chars().all(|c| matches!(c, ' ' | '\t' | ','));
        if self.taken[index] || !is_same_line {
            return None;
        }
        self.taken[index] = true;
        Some((index, span.end))
    }

    /// A comment as it is written, without spaces at its end.
    fn comment(&self, index: usize) -> String {
        self.slice(self.comments[index].span).trim_end().to_string()
    }

    /// Whether there is an empty line between two offsets.
    pub(super) fn has_gap(&self, from: usize, to: usize) -> bool {
        let between = self.source.get(from..to).unwrap_or("");
        let mut lines = between.split('\n');
        // The first and the last piece are parts of lines with code on them.
        let (_, _) = (lines.next(), lines.next_back());
        lines.any(|line| line.trim().is_empty())
    }

    /// Takes the comments in `start..end` as lines of their own. For places
    /// that are not rows but can have a comment above them, such as the calls
    /// of a chain.
    pub(super) fn comments_between(&mut self, start: usize, end: usize) -> Vec<Doc> {
        let lines = self.take(start, end);
        (lines.into_iter())
            .flat_map(|text| [Doc::Hard, Doc::Text(text)])
            .collect()
    }
}

/// Rows below each other, each on lines of its own, with `after` behind each
/// one. The lines are separated, but nothing stands before the first or
/// after the last.
pub(super) fn stack(rows: Rows, after: &'static str) -> Doc {
    let mut docs = Vec::new();
    let line = |docs: &mut Vec<Doc>, blank: bool| {
        if !docs.is_empty() {
            docs.push(Doc::Hard);
            if blank {
                docs.push(Doc::Hard);
            }
        }
    };
    for row in rows.rows {
        for note in row.leading {
            line(&mut docs, note.blank);
            docs.push(Doc::Text(note.text));
        }
        line(&mut docs, row.blank);
        docs.push(row.doc);
        docs.push(Doc::text(after));
        docs.extend(row.trailing.map(Doc::Comment));
    }
    for note in rows.dangling {
        line(&mut docs, note.blank);
        docs.push(Doc::Text(note.text));
    }
    concat(docs)
}

/// How a list in brackets looks.
pub(super) struct Brackets {
    pub open: &'static str,
    pub close: &'static str,
    /// Whether a space stands inside of the brackets, as in `{ x: 1 }`.
    pub spaced: bool,
    /// Whether the writer started the list on a new line. Then it stays one
    /// item per line.
    pub broken: bool,
    /// What comes after the last item without a comma, such as the `..` of a
    /// pattern.
    pub tail: Option<&'static str>,
}

/// Items with commas between them: on one line if they fit, and otherwise
/// each on its own line.
pub(super) fn list(brackets: Brackets, rows: Rows) -> Doc {
    let Brackets {
        open,
        close,
        spaced,
        broken,
        tail,
    } = brackets;
    if rows.is_empty() && tail.is_none() {
        return Doc::text(format!("{open}{close}"));
    }
    // A comment needs the rest of its line, so the items can't share one.
    let broken = broken || rows.has_comments();
    let edge = match spaced {
        true => Doc::Line,
        false => Doc::Soft,
    };
    let mut docs = Vec::new();
    // A comment needs the rest of its line, so what follows one always
    // starts a new line.
    let mut after_note = false;
    let mut next = |docs: &mut Vec<Doc>, blank: bool, is_note: bool| {
        match docs.is_empty() {
            true => docs.push(edge.clone()),
            false => {
                // Empty lines are kept only in a list that is spread out.
                if blank && broken {
                    docs.push(Doc::Hard);
                }
                docs.push(match after_note {
                    true => Doc::Hard,
                    false => Doc::Line,
                });
            }
        }
        after_note = is_note;
    };
    let count = rows.rows.len();
    for (index, row) in rows.rows.into_iter().enumerate() {
        for note in row.leading {
            next(&mut docs, note.blank, true);
            docs.push(Doc::Text(note.text));
        }
        next(&mut docs, row.blank, false);
        docs.push(row.doc);
        match index + 1 == count && tail.is_none() {
            true => docs.push(Doc::IfBroken(",")),
            false => docs.push(Doc::text(",")),
        }
        docs.extend(row.trailing.map(Doc::Comment));
    }
    if let Some(tail) = tail {
        next(&mut docs, false, false);
        docs.push(Doc::text(tail));
    }
    for note in rows.dangling {
        next(&mut docs, note.blank, true);
        docs.push(Doc::Text(note.text));
    }
    let after_note = after_note;
    let inside = Doc::indent(concat(docs));
    // The closing bracket can't share a line with a comment either.
    let edge = match after_note {
        true => Doc::Hard,
        false => edge,
    };
    Doc::group_if(
        concat([Doc::text(open), inside, edge, Doc::text(close)]),
        broken,
    )
}
