//! The formatter: one style for all Nawia code, with no options.
//!
//! It works on the tree, so it can't change what a program means by accident:
//! what it prints is what the parser read. Three things are not in the tree
//! and come from the source: comments, empty lines, and a few choices of the
//! writer about where lines end.
//!
//! # The style
//!
//! - Two spaces for each level, and lines of at most 80 columns where the
//!   code allows it.
//! - What stands between brackets is on one line if it fits. If not, each
//!   item gets its own line, with a comma after the last one too.
//! - Three choices of the writer are kept. A list whose first item starts on
//!   a new line stays one item per line. A block that is written on one line
//!   stays on one line, if it fits. A chain of calls with a line break before
//!   a `.` keeps one call per line.
//! - One empty line stays one empty line, and several become one. Functions,
//!   structs and enums always have an empty line between them.
//! - Comments stay where they are. Comments at the ends of lines that follow
//!   each other are lined up.
//!
//! # How it works
//!
//! `items`, `statements`, `expressions` and `patterns` turn the tree into a
//! [`doc::Doc`], a description of the code that leaves open where lines end.
//! `rows` puts the comments back in. Then `doc::print` picks the line ends.

mod doc;
mod expressions;
mod items;
mod patterns;
mod rows;
mod statements;

use nawia_diagnostics::{Diagnostic, Span};

use crate::{Comment, Token, TokenKind, lexer, parse};
use doc::Doc;

/// Formats a program. If it has mistakes that keep the parser from reading
/// it, they come back instead: a formatter that guesses could lose code.
pub fn format(source: &str) -> Result<String, Vec<Diagnostic>> {
    let parsed = parse(source);
    if !parsed.diagnostics.is_empty() {
        return Err(parsed.diagnostics);
    }
    let (tokens, _, _) = lexer::scan(source);
    let mut formatter = Formatter {
        source,
        tokens: &tokens,
        comments: &parsed.comments,
        taken: vec![false; parsed.comments.len()],
    };
    let lines = formatter.program(&parsed.program);
    // Every comment has a place in the result. If one was ever left out, the
    // code stays as it is: untidy code is better than a lost comment.
    let has_all = formatter.taken.iter().all(|&taken| taken);
    debug_assert!(has_all, "a comment has no place");
    match has_all {
        true => Ok(doc::join(&lines)),
        false => Ok(source.to_string()),
    }
}

struct Formatter<'a> {
    source: &'a str,
    /// The tokens say where brackets are and where lines end, which the tree
    /// doesn't keep.
    tokens: &'a [Token],
    comments: &'a [Comment],
    /// Which comments are already part of the result. Each one has to get
    /// there exactly once.
    taken: Vec<bool>,
}

impl Formatter<'_> {
    /// The source text of a span. Numbers and strings are printed as they
    /// were written, so `1_000` and `0xff` stay what they are.
    fn slice(&self, span: Span) -> &str {
        self.source.get(span.start..span.end).unwrap_or("")
    }

    /// The index of the first token at or after an offset.
    fn token_at(&self, offset: usize) -> usize {
        self.tokens
            .partition_point(|token| token.span.start < offset)
    }

    /// Whether the token after this one starts on a new line.
    fn breaks_after(&self, token: usize) -> bool {
        self.starts_line(token + 1)
    }

    /// Whether this token starts on a new line.
    fn starts_line(&self, token: usize) -> bool {
        (self.tokens.get(token)).is_some_and(|token| token.newline_before)
    }

    /// The index of the bracket that closes the one at `open`.
    fn closer(&self, open: usize) -> usize {
        use TokenKind::*;
        let mut depth = 0_usize;
        for (index, token) in self.tokens.iter().enumerate().skip(open) {
            match token.kind {
                LeftParen | LeftBracket | LeftBrace | InterpolationStart => depth += 1,
                RightParen | RightBracket | RightBrace | InterpolationEnd => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return index;
                    }
                }
                _ => {}
            }
        }
        self.tokens.len().saturating_sub(1)
    }

    /// Where the token with this index starts.
    fn start_of(&self, token: usize) -> usize {
        (self.tokens.get(token)).map_or(self.source.len(), |token| token.span.start)
    }

    /// Whether the source has a line break in this span.
    fn has_line_break(&self, span: Span) -> bool {
        self.slice(span).contains('\n')
    }
}

/// Puts pieces in a row.
fn concat(docs: impl IntoIterator<Item = Doc>) -> Doc {
    Doc::Concat(docs.into_iter().collect())
}
