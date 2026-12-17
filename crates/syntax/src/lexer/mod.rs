//! The lexer turns text into tokens: `let x = 1` becomes `Let`, `Lower`,
//! `Equal`, `Int(1)`.
//!
//! # A state machine with a stack
//!
//! Most tokens form a *regular language*: a finite automaton can recognise
//! them, by reading one character after another and remembering only which
//! state it is in. Names, numbers and symbols work like that. Their states
//! aren't written down as data here. Being in a state means being at a certain
//! place in the code, for example after the decimal point in `number`.
//!
//! Strings are the exception, because `{` in a string starts code, and that
//! code can hold strings again:
//!
//! ```text
//! "hello {names.join(", ")}, welcome"
//! ```
//!
//! Is the second `"` the end of the string? That depends on how deep we are,
//! and a finite automaton can't count without a limit. So the lexer also keeps
//! a stack of modes, which makes it a *pushdown automaton*. The top of the
//! stack says what the next character means. An empty stack means code.
//!
//! ```text
//!                  "                              {
//!           ┌── push String ──┐       ┌── push Interpolation ──┐
//!           │                 ▼       │                        ▼
//! start ─▶ code              string ──┘                       code ──┐ {
//!           ▲                 │   ▲                            │ ▲   │ push
//!           └────── pop ──────┘   └──────────── pop ───────────┘ └───┘ Block
//!                  "                              }
//! ```
//!
//! Both boxes called "code" are the same state. Only the stack differs, and
//! that is how a `}` knows what it closes: with `Block` on top it ends a
//! block, and with `Interpolation` on top it leads back into the string.
//!
//! For the example above, the stack changes like this:
//!
//! | After reading | Stack |
//! |---|---|
//! | `"` | String |
//! | `hello {` | String, Interpolation |
//! | `names.join("` | String, Interpolation, String |
//! | `, "` | String, Interpolation |
//! | `)}` | String |
//! | `, welcome"` | empty |
//!
//! # The longest token wins
//!
//! `a<=b` could be read as `<` and `=`, but every token is as long as it can
//! be, so it is `<=`. This rule is called *maximal munch*.
//!
//! # Mistakes
//!
//! The lexer never stops at a mistake. It notes the problem, makes the best
//! guess at what was meant, and goes on. A good guess matters: if a missing
//! `"` swallowed the `)` behind it, the parser would complain about that too,
//! and one mistake would give two errors.

mod characters;
mod errors;
mod number;
mod string;

use nawia_diagnostics::{Diagnostic, Edit, Span};

use crate::habits::{self, Found};
use crate::{Comment, CommentKind, Token, TokenKind};
use characters::{is_name_continue, is_name_start, lookalike, quote_of};
pub use errors::LEXER_CODES;
pub(crate) use errors::int_too_big;
use errors::{Problem, ProblemKind};
use string::OpenString;

/// What the lexer found in a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Lexed {
    /// The tokens in order. The last one is always `Eof`.
    pub tokens: Vec<Token>,
    /// The comments in order.
    pub comments: Vec<Comment>,
    /// What is wrong, in the order of the file.
    pub diagnostics: Vec<Diagnostic>,
}

/// Splits a source text into tokens. Works for every input, however broken.
pub fn lex(source: &str) -> Lexed {
    let (tokens, comments, found) = scan(source);
    Lexed {
        tokens,
        comments,
        diagnostics: habits::join(found),
    }
}

/// Does the work of [`lex`], but leaves repeated mistakes apart. The parser may
/// still find out that some of them are part of a bigger one.
pub(crate) fn scan(source: &str) -> (Vec<Token>, Vec<Comment>, Vec<Found>) {
    let lexer = Lexer::new(source).run();
    let found = errors::explain(source, lexer.problems);
    (lexer.tokens, lexer.comments, found)
}

/// An entry of the mode stack.
#[derive(Debug)]
enum Mode {
    /// Inside `{ }` in code.
    Block,
    /// Inside `{ }` in a string. `open` is the offset of the `{`, and `token`
    /// the index of its token.
    Interpolation { open: usize, token: usize },
    /// Between quotes.
    String(OpenString),
}

#[derive(Debug)]
struct Lexer<'s> {
    source: &'s str,
    /// The offset of the next character to read.
    pos: usize,
    modes: Vec<Mode>,
    /// How many of the modes are strings. If any are, a newline is a mistake.
    open_strings: usize,

    tokens: Vec<Token>,
    comments: Vec<Comment>,
    problems: Vec<Problem>,

    /// Whether the next token comes after a newline.
    newline_before: bool,
    /// Where the current line starts.
    line_start: usize,
    /// Whether a missing `}` was already repaired on this line. Once per line
    /// is enough, and the limit keeps the running time in check.
    repaired_line: bool,
    /// Set when there is no `*/` in the rest of the file, so that we don't
    /// search for it again at every `/*`.
    no_comment_end: bool,
}

impl<'s> Lexer<'s> {
    fn new(source: &'s str) -> Self {
        Lexer {
            source,
            pos: 0,
            modes: Vec::new(),
            open_strings: 0,
            tokens: Vec::new(),
            comments: Vec::new(),
            problems: Vec::new(),
            newline_before: false,
            line_start: 0,
            repaired_line: false,
            no_comment_end: false,
        }
    }

    fn run(mut self) -> Self {
        // Some Windows editors put this mark at the start of every file.
        if self.rest().starts_with('\u{feff}') {
            self.pos += '\u{feff}'.len_utf8();
        }
        loop {
            match self.modes.last() {
                Some(Mode::String(string)) => {
                    let quote = string.quote;
                    self.string_step(quote);
                }
                _ if self.pos == self.source.len() && self.open_strings == 0 => break,
                _ => self.code_step(),
            }
        }
        self.push(TokenKind::Eof, Span::at(self.pos));
        self
    }

    /// Reads one token, comment or space in code. The first character decides
    /// which, like the first step out of the start state of an automaton.
    fn code_step(&mut self) {
        let start = self.pos;
        let Some(c) = self.peek() else {
            return self.line_end_in_interpolation();
        };
        match c {
            '\n' if self.open_strings > 0 => self.line_end_in_interpolation(),
            '\n' => {
                self.pos += 1;
                self.start_line(self.pos);
            }
            ' ' | '\t' | '\r' => self.pos += 1,
            '/' if self.rest().starts_with("//") => self.line_comment(),
            '/' if self.rest().starts_with("/*") => self.block_comment(),
            '#' if self.open_strings == 0 => self.hash_comment(),
            '0'..='9' => self.number(),
            '.' if self.is_number_without_start() => self.number_without_start(),
            // The second and third look like a semicolon. One is the Greek
            // question mark, the other is used in Chinese and Japanese text.
            ';' | '\u{37e}' | '；' => self.semicolon(c),
            _ if is_name_start(c) => self.name(),
            _ => {
                if let Some(quote) = quote_of(c)
                    && self.can_open_string(quote)
                {
                    self.open_string(quote, c);
                } else if let Some((kind, length)) = symbol(self.rest()) {
                    self.pos += length;
                    self.symbol(kind, start);
                } else {
                    self.unexpected(c);
                }
            }
        }
    }

    /// Adds a symbol and keeps the mode stack up to date.
    fn symbol(&mut self, kind: TokenKind, start: usize) {
        let token = self.tokens.len();
        self.push(kind, Span::new(start, self.pos));
        match self.tokens[token].kind {
            TokenKind::LeftBrace => self.modes.push(Mode::Block),
            // A `}` too many has nothing to pop. The parser reports it.
            TokenKind::RightBrace => {
                if let Some(Mode::Interpolation { .. }) = self.modes.pop() {
                    self.tokens[token].kind = TokenKind::InterpolationEnd;
                }
            }
            _ => {}
        }
    }

    /// Reads a name or a keyword: a letter or `_`, then letters, digits and `_`.
    fn name(&mut self) {
        let start = self.pos;
        self.eat_while(is_name_continue);
        let span = Span::new(start, self.pos);
        let text = &self.source[start..self.pos];
        if !text.is_ascii() {
            self.problem(ProblemKind::NonAsciiName, span);
        }
        let kind = if text == "_" {
            TokenKind::Underscore
        } else if let Some(keyword) = TokenKind::keyword(text) {
            keyword
        } else if text.starts_with(char::is_uppercase) {
            TokenKind::Upper
        } else {
            TokenKind::Lower
        };
        self.push(kind, span);
    }

    fn line_comment(&mut self) {
        let text = &self.source[self.pos..self.line_end()];
        // A row of slashes is a separator and not documentation.
        let is_doc = text.starts_with("///") && !text.starts_with("////");
        let kind = if is_doc {
            CommentKind::Doc
        } else {
            CommentKind::Line
        };
        self.comment(kind, self.line_end());
    }

    /// `# a comment`, as in Python and shell scripts. Skipping the line avoids
    /// an error for every word in it.
    fn hash_comment(&mut self) {
        let start = self.pos;
        let marks = self.rest().len() - self.rest().trim_start_matches('#').len();
        self.problem(ProblemKind::HashComment, Span::new(start, start + marks));
        self.comment(CommentKind::Foreign, self.line_end());
    }

    /// `/* a comment */`, as in C.
    fn block_comment(&mut self) {
        let start = self.pos;
        let in_string = self.open_strings > 0;
        // Strings stay on one line, so the code in them does too.
        let limit = if in_string {
            self.line_end()
        } else {
            self.source.len()
        };
        let length = match self.no_comment_end {
            true => None,
            false => self.source[start + 2..limit].find("*/"),
        };
        let (end, edits) = match length {
            Some(length) => {
                let end = start + 2 + length + 2;
                let rest = self.source[end..].trim_start_matches([' ', '\t', '\r']);
                let is_last = rest.is_empty() || rest.starts_with('\n');
                // With code behind it, `//` would hide that code.
                let edits = if in_string || !is_last {
                    Vec::new()
                } else {
                    self.line_comment_edits(start, end)
                };
                (end, edits)
            }
            // Without an end, skip only this line. The rest of the file may
            // have other mistakes to report.
            None => {
                self.no_comment_end |= !in_string;
                let edit = Edit::new(Span::new(start, start + 2), "//");
                let edits = if in_string { Vec::new() } else { vec![edit] };
                (self.line_end(), edits)
            }
        };
        self.problem(
            ProblemKind::BlockComment { edits },
            Span::new(start, start + 2),
        );
        self.comment(CommentKind::Foreign, end);
        if let Some(newline) = self.source[start..end].rfind('\n') {
            self.start_line(start + newline + 1);
        }
    }

    /// The edits that turn `/* ... */` into lines that start with `//`.
    fn line_comment_edits(&self, start: usize, end: usize) -> Vec<Edit> {
        let close = end - 2;
        let mut edits = vec![Edit::new(Span::new(start, start + 2), "//")];
        let mut line_start = start + 2;
        for (i, line) in self.source[line_start..close].split('\n').enumerate() {
            let text = line.trim_start();
            let text_start = line_start + (line.len() - text.len());
            line_start += line.len() + 1;
            if i == 0 || text.trim_end().is_empty() {
                continue;
            }
            // Many people start every line of such a comment with a `*`.
            edits.push(match text.starts_with('*') {
                true => Edit::new(Span::new(text_start, text_start + 1), "//"),
                false => Edit::new(Span::at(text_start), "// "),
            });
        }
        let before_close = self.source[start + 2..close].trim_end_matches([' ', '\t']);
        if before_close.ends_with('\n') {
            edits.push(Edit::new(Span::new(close, end), "//"));
        } else {
            let text_end = start + 2 + before_close.len();
            edits.push(Edit::new(Span::new(text_end, end), ""));
        }
        edits
    }

    /// Adds a comment that starts here, and moves behind it.
    fn comment(&mut self, kind: CommentKind, end: usize) {
        let span = Span::new(self.pos, end);
        self.comments.push(Comment { kind, span });
        self.pos = end;
    }

    /// Reports a semicolon, then acts as if there was a newline instead, so
    /// that two statements on one line don't give a second error.
    fn semicolon(&mut self, c: char) {
        let start = self.pos;
        self.pos += c.len_utf8();
        let rest = self.rest();
        let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        let next = rest[spaces..].chars().next();
        let is_last = self.open_strings > 0
            || matches!(next, None | Some('\r' | '\n' | '/' | '}' | ')' | ';'));
        let edit = if is_last {
            Edit::new(Span::new(start, self.pos), "")
        } else {
            let indent: String = self.source[self.line_start..start]
                .chars()
                .take_while(|c| matches!(c, ' ' | '\t'))
                .take(80)
                .collect();
            Edit::new(Span::new(start, self.pos + spaces), format!("\n{indent}"))
        };
        self.problem(ProblemKind::Semicolon { edit }, Span::new(start, self.pos));
        self.newline_before = true;
    }

    /// Handles a character that can't start any token.
    fn unexpected(&mut self, c: char) {
        let start = self.pos;
        self.pos += c.len_utf8();

        if let Some(found) = lookalike(c) {
            let kind = ProblemKind::Lookalike(found);
            self.problem(kind, Span::new(start, self.pos));
            // Go on as if the right character had been there.
            if let Some((kind, _)) = symbol(found.replacement) {
                self.symbol(kind, start);
            }
            return;
        }

        if c == '&' {
            let after_value = !self.newline_before
                && (self.tokens.last()).is_some_and(|t| t.kind.ends_expression());
            let replacement = if after_value { "&&" } else { "" };
            let span = Span::new(start, self.pos);
            self.problem(
                ProblemKind::UnknownCharacter {
                    replacement: Some(replacement),
                },
                span,
            );
            // `&x` is a reference in other languages. Reading it as `x` is the
            // best guess, so then there is no token at all.
            if after_value {
                self.push(TokenKind::AndAnd, span);
            }
            return;
        }

        // One error for a whole row: `@@@`, or an emoji made of several parts.
        self.eat_while(|next| match c.is_ascii() {
            true => next == c,
            false => {
                !next.is_ascii()
                    && !is_name_start(next)
                    && quote_of(next).is_none()
                    && lookalike(next).is_none()
            }
        });
        let span = Span::new(start, self.pos);
        self.problem(ProblemKind::UnknownCharacter { replacement: None }, span);
        self.push(TokenKind::Unknown, span);
    }

    // Small helpers.

    fn rest(&self) -> &'s str {
        &self.source[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.char_at(self.pos)
    }

    fn char_at(&self, offset: usize) -> Option<char> {
        self.source[offset..].chars().next()
    }

    /// The byte at an offset, or 0 after the end. For looking ahead at ASCII.
    fn byte_at(&self, offset: usize) -> u8 {
        self.source.as_bytes().get(offset).copied().unwrap_or(0)
    }

    fn eat_while(&mut self, mut wanted: impl FnMut(char) -> bool) {
        let rest = self.rest();
        self.pos += rest.find(|c| !wanted(c)).unwrap_or(rest.len());
    }

    /// Where the current line ends, before its line ending.
    fn line_end(&self) -> usize {
        match self.rest().find('\n') {
            Some(length) => {
                let line = &self.rest()[..length];
                self.pos + line.strip_suffix('\r').unwrap_or(line).len()
            }
            None => self.source.len(),
        }
    }

    fn start_line(&mut self, line_start: usize) {
        self.newline_before = true;
        self.line_start = line_start;
        self.repaired_line = false;
    }

    fn push(&mut self, kind: TokenKind, span: Span) {
        let newline_before = std::mem::take(&mut self.newline_before);
        self.tokens.push(Token {
            kind,
            span,
            newline_before,
        });
    }

    fn problem(&mut self, kind: ProblemKind, span: Span) {
        self.problems.push(Problem { kind, span });
    }
}

/// Recognises a symbol at the start of the text and says how long it is.
///
/// This is a small automaton too: the three characters are the path it takes,
/// and the order of the arms makes the longest symbol win.
fn symbol(text: &str) -> Option<(TokenKind, usize)> {
    use TokenKind::*;
    let mut bytes = text.bytes();
    let mut next = || bytes.next().unwrap_or(0);
    Some(match (next(), next(), next()) {
        (b'.', b'.', b'=') => (DotDotEqual, 3),

        (b'.', b'.', _) => (DotDot, 2),
        (b'-', b'>', _) => (Arrow, 2),
        (b'=', b'>', _) => (FatArrow, 2),
        (b'&', b'&', _) => (AndAnd, 2),
        (b'|', b'|', _) => (OrOr, 2),
        (b'=', b'=', _) => (EqualEqual, 2),
        (b'!', b'=', _) => (BangEqual, 2),
        (b'<', b'=', _) => (LessEqual, 2),
        (b'>', b'=', _) => (GreaterEqual, 2),
        (b'+', b'=', _) => (PlusEqual, 2),
        (b'-', b'=', _) => (MinusEqual, 2),
        (b'*', b'=', _) => (StarEqual, 2),
        (b'/', b'=', _) => (SlashEqual, 2),
        (b'%', b'=', _) => (PercentEqual, 2),

        (b'(', ..) => (LeftParen, 1),
        (b')', ..) => (RightParen, 1),
        (b'[', ..) => (LeftBracket, 1),
        (b']', ..) => (RightBracket, 1),
        (b'{', ..) => (LeftBrace, 1),
        (b'}', ..) => (RightBrace, 1),
        (b',', ..) => (Comma, 1),
        (b':', ..) => (Colon, 1),
        (b'.', ..) => (Dot, 1),
        (b'?', ..) => (Question, 1),
        (b'|', ..) => (Pipe, 1),
        (b'+', ..) => (Plus, 1),
        (b'-', ..) => (Minus, 1),
        (b'*', ..) => (Star, 1),
        (b'/', ..) => (Slash, 1),
        (b'%', ..) => (Percent, 1),
        (b'!', ..) => (Bang, 1),
        (b'<', ..) => (Less, 1),
        (b'>', ..) => (Greater, 1),
        (b'=', ..) => (Equal, 1),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
