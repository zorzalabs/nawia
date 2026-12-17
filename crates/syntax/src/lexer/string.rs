//! Strings: text, escapes and interpolation, and what to do when a quote or a
//! brace is missing.
//!
//! A string ends on the line where it starts. So at the end of a line we know
//! that something is missing, and can look back at the line for the most
//! likely place.

use nawia_diagnostics::{Edit, Span};

use super::characters::{Quote, quote_of};
use super::errors::{BraceFix, EscapeMistake, ProblemKind};
use super::{Lexer, Mode};
use crate::TokenKind;

/// A string that hasn't ended yet.
#[derive(Debug)]
pub(super) struct OpenString {
    pub quote: Quote,
    /// The opening quote.
    open: Span,
    /// How many tokens, comments and problems there were before the string, so
    /// that we can go back if it turns out not to be one.
    tokens: usize,
    comments: usize,
    problems: usize,
    /// Plain `"`s inside `'...'`. They need a backslash once the quotes around
    /// them are fixed.
    inner_quotes: Vec<usize>,
}

impl Lexer<'_> {
    /// Whether a quote here should start a string. A lone `'` is more likely
    /// a typo, so it needs a partner on the same line.
    pub(super) fn can_open_string(&self, quote: Quote) -> bool {
        quote != Quote::Single
            || (self.rest().chars().skip(1))
                .take_while(|&c| c != '\n')
                .any(|c| quote.is_closed_by(c))
    }

    pub(super) fn open_string(&mut self, quote: Quote, c: char) {
        let open = Span::new(self.pos, self.pos + c.len_utf8());
        self.modes.push(Mode::String(OpenString {
            quote,
            open,
            tokens: self.tokens.len(),
            comments: self.comments.len(),
            problems: self.problems.len(),
            inner_quotes: Vec::new(),
        }));
        self.open_strings += 1;
        self.pos = open.end;
        self.push(TokenKind::StringStart, open);
    }

    /// Ends the string on top of the stack, and reports its quotes if they
    /// were the wrong kind.
    fn end_string(&mut self, close: Option<Span>) {
        let Some(Mode::String(string)) = self.modes.pop() else {
            return;
        };
        self.open_strings -= 1;
        self.push(TokenKind::StringEnd, close.unwrap_or(Span::at(self.pos)));
        if string.quote == Quote::Straight {
            return;
        }
        let mut edits = vec![Edit::new(string.open, "\"")];
        let inner = string.inner_quotes.iter();
        edits.extend(inner.map(|&at| Edit::new(Span::at(at), "\\")));
        if let Some(close) = close
            && &self.source[close.start..close.end] != "\""
        {
            edits.push(Edit::new(close, "\""));
        }
        self.problem(ProblemKind::WrongQuotes { edits }, string.open);
    }

    /// Reads text up to the next quote, `{` or line end, and handles that.
    pub(super) fn string_step(&mut self, quote: Quote) {
        let start = self.pos;
        let mut end = start;
        // Find the end first and look at the escapes later. If a quote is
        // missing, the text may turn out to be shorter.
        let stop = loop {
            match self.char_at(end) {
                None | Some('\n') => break None,
                Some('\r') if self.byte_at(end + 1) == b'\n' => break None,
                Some('\\') => end = self.escape_end(end),
                Some(c) if c == '{' || quote.is_closed_by(c) => break Some(c),
                Some(c) => end += c.len_utf8(),
            }
        };
        match stop {
            None => self.line_end_in_string(quote, start, end),
            Some('{') => {
                self.text(start, end);
                self.pos = end + 1;
                self.modes.push(Mode::Interpolation {
                    open: end,
                    token: self.tokens.len(),
                });
                self.push(TokenKind::InterpolationStart, Span::new(end, end + 1));
            }
            Some(c) => {
                self.text(start, end);
                self.pos = end + c.len_utf8();
                self.end_string(Some(Span::new(end, self.pos)));
            }
        }
    }

    /// Adds the text between two offsets, with its escapes replaced.
    fn text(&mut self, start: usize, end: usize) {
        self.pos = end;
        if start == end {
            return;
        }
        let mut value = String::with_capacity(end - start);
        let mut quotes = Vec::new();
        let mut at = start;
        while at < end
            && let Some(c) = self.char_at(at)
        {
            if c != '\\' {
                if c == '"' {
                    quotes.push(at);
                }
                value.push(c);
                at += c.len_utf8();
                continue;
            }
            let span = Span::new(at, self.escape_end(at).min(end));
            if span.len() == 1 {
                // A `\` at the end of the line. The quote is missing too, and
                // that error is enough.
                value.push('\\');
                break;
            }
            match read_escape(&self.source[span.start..span.end]) {
                Ok(c) => value.push(c),
                Err(problem) => {
                    value.push_str(&self.source[span.start..span.end]);
                    self.problem(problem, span);
                }
            }
            at = span.end;
        }
        if let Some(Mode::String(string)) = self.modes.last_mut() {
            string.inner_quotes.extend(quotes);
        }
        self.push(TokenKind::Text(value), Span::new(start, end));
    }

    /// Where the escape that starts at `at` ends. It also finds the end of
    /// broken ones, so that the error covers all of it.
    fn escape_end(&self, at: usize) -> usize {
        let count = |from: usize, most: usize, wanted: fn(&u8) -> bool| {
            let bytes = &self.source.as_bytes()[from..];
            from + bytes.iter().take(most).take_while(|b| wanted(b)).count()
        };
        let after = at + 2;
        match self.char_at(at + 1) {
            None | Some('\n') => at + 1,
            Some('\r') if self.byte_at(after) == b'\n' => at + 1,
            Some('u') if self.byte_at(after) == b'{' => {
                let end = count(after + 1, usize::MAX, u8::is_ascii_alphanumeric);
                end + (self.byte_at(end) == b'}') as usize
            }
            Some('u') => count(after, 6, u8::is_ascii_hexdigit),
            Some('x') => count(after, 2, u8::is_ascii_hexdigit),
            Some(c) => at + 1 + c.len_utf8(),
        }
    }

    /// The line ended, and the text from `start` to `end` has no closing quote.
    fn line_end_in_string(&mut self, quote: Quote, start: usize, end: usize) {
        if self.open_strings > 1 {
            if !self.repaired_line {
                self.repaired_line = true;
                return self.close_brace_before_string();
            }
            self.text(start, end);
            return self.give_up_on_line();
        }

        let Some(Mode::String(string)) = self.modes.last() else {
            return;
        };
        let (open, token) = (string.open, string.tokens);

        // "text” with a curly quote at the end.
        let raw = &self.source[start..end];
        if quote == Quote::Straight
            && let Some((at, c)) =
                (raw.char_indices()).find(|&(_, c)| quote_of(c) == Some(Quote::Curly))
            && c == '”'
        {
            let close = Span::new(start + at, start + at + c.len_utf8());
            self.text(start, close.start);
            let fix = Some(Edit::new(close, "\""));
            self.problem(ProblemKind::UnterminatedString { fix }, open);
            self.pos = close.end;
            return self.end_string(Some(close));
        }

        let likely_end = self.likely_string_end(token, start, end);
        self.text(start, likely_end.unwrap_or(end));
        let fix = likely_end.map(|at| Edit::new(Span::at(at), "\""));
        self.problem(ProblemKind::UnterminatedString { fix }, open);
        self.end_string(None);
    }

    /// Guesses where the missing quote belongs. Usually that's the end of the
    /// line, but in `print("hello)` the `)` is not part of the text.
    fn likely_string_end(&self, string: usize, start: usize, end: usize) -> Option<usize> {
        let text = self.source[start..end].trim_end_matches([' ', '\t']);
        if text.is_empty() && self.tokens.len() == string + 1 {
            // Nothing after the quote. Maybe it is the closing quote of a
            // string that never started, so there is nothing to suggest.
            return None;
        }
        let mut likely = text.len();
        if let Some(bracket) = self.open_bracket_on_line(string) {
            let tail = text.trim_end_matches([')', ']', ',', ';', ' ']).len();
            let closers = unmatched_closers(text);
            let closer = closers
                .iter()
                .find(|&&(at, closer)| at >= tail && closer == bracket);
            if let Some(&(at, _)) = closer {
                likely = text[..at].trim_end().len();
            }
        }
        // After a backslash, a quote would not end the string.
        (!text[..likely].ends_with('\\')).then_some(start + likely)
    }

    /// The bracket that would close the innermost one opened on this line
    /// before the token with this index.
    fn open_bracket_on_line(&self, before: usize) -> Option<char> {
        let line = self.tokens[..=before]
            .iter()
            .rposition(|token| token.newline_before)
            .unwrap_or(0);
        let mut open = Vec::new();
        for token in &self.tokens[line..before] {
            match token.kind {
                TokenKind::LeftParen => open.push(')'),
                TokenKind::LeftBracket => open.push(']'),
                TokenKind::RightParen | TokenKind::RightBracket => {
                    open.pop();
                }
                _ => {}
            }
        }
        open.pop()
    }

    /// The line ended in a string inside an interpolation, as in
    /// `print("hi {name")`. The quote that seemed to open this inner string is
    /// really the end of the outer one, and the `}` before it is missing. So
    /// go back to that quote and put the `}` there.
    fn close_brace_before_string(&mut self) {
        let Some(Mode::String(inner)) = self.modes.pop() else {
            return;
        };
        self.open_strings -= 1;
        self.tokens.truncate(inner.tokens);
        self.comments.truncate(inner.comments);
        self.problems.truncate(inner.problems);
        self.pos = inner.open.start;

        let mut missing = String::from("}");
        while let Some(Mode::Block) = self.modes.last() {
            self.modes.pop();
            self.push(TokenKind::RightBrace, Span::at(self.pos));
            missing.push('}');
        }
        if let Some(Mode::Interpolation { open, token }) = self.modes.pop() {
            let fix = if self.tokens.len() == token + 1 {
                // `"{"` is text with a brace in it and no code at all.
                self.tokens[token].kind = TokenKind::Text("{".to_string());
                BraceFix::Escape
            } else {
                self.push(TokenKind::InterpolationEnd, Span::at(self.pos));
                BraceFix::Close(Edit::new(Span::at(self.pos), missing))
            };
            let kind = ProblemKind::UnclosedInterpolation { fix };
            self.problem(kind, Span::new(open, open + 1));
        }
    }

    /// The line ended in the code of an interpolation.
    pub(super) fn line_end_in_interpolation(&mut self) {
        // In `if name == "Ada {` the brace starts a block, and the quote
        // before it is missing.
        if self.open_strings == 1
            && let Some(&Mode::Interpolation { open, token }) = self.modes.last()
            && self.source[open + 1..self.pos].trim().is_empty()
            && self.source[..open].ends_with([' ', '\t'])
        {
            self.modes.pop();
            self.tokens.truncate(token);
            // Odd spaces after the brace were reported, and will be read again.
            while self.problems.last().is_some_and(|p| p.span.start > open) {
                self.problems.pop();
            }
            return self.end_string_before_block(open);
        }
        self.give_up_on_line();
    }

    /// Ends the string before the spaces in front of `brace`, and goes back
    /// there to read the brace as code.
    fn end_string_before_block(&mut self, brace: usize) {
        let Some(Mode::String(string)) = self.modes.last() else {
            return;
        };
        let (opening, text_start) = (string.open, string.open.end);
        let before = &self.source[text_start..brace];
        self.pos = text_start + before.trim_end_matches([' ', '\t']).len();
        if let Some(last) = self.tokens.last_mut()
            && let TokenKind::Text(value) = &mut last.kind
        {
            // The spaces are the same in the source and in the value.
            let spaces = last.span.end - self.pos.max(last.span.start);
            value.truncate(value.len() - spaces);
            last.span.end -= spaces;
            if value.is_empty() {
                self.tokens.pop();
            }
        }
        let fits = !self.source[..self.pos].ends_with('\\');
        let fix = fits.then(|| Edit::new(Span::at(self.pos), "\""));
        self.problem(ProblemKind::UnterminatedString { fix }, opening);
        self.end_string(None);
    }

    /// Reports the innermost open `{` and closes everything that is open in
    /// the string, so that the next line starts fresh.
    fn give_up_on_line(&mut self) {
        let open = self.modes.iter().rev().find_map(|mode| match mode {
            Mode::Interpolation { open, .. } => Some(*open),
            _ => None,
        });
        if let Some(open) = open {
            let fix = BraceFix::Unsure;
            let kind = ProblemKind::UnclosedInterpolation { fix };
            self.problem(kind, Span::new(open, open + 1));
        }
        let here = Span::at(self.pos);
        while self.open_strings > 0 {
            match self.modes.last() {
                Some(Mode::String(_)) => self.end_string(None),
                Some(Mode::Interpolation { .. }) => {
                    self.modes.pop();
                    self.push(TokenKind::InterpolationEnd, here);
                }
                Some(Mode::Block) => {
                    self.modes.pop();
                    self.push(TokenKind::RightBrace, here);
                }
                None => break,
            }
        }
    }
}

/// Closing brackets in a text that don't have an opening one in it.
fn unmatched_closers(text: &str) -> Vec<(usize, char)> {
    let mut open = 0;
    let mut closers = Vec::new();
    for (at, c) in text.char_indices() {
        match c {
            '(' | '[' => open += 1,
            ')' | ']' if open > 0 => open -= 1,
            ')' | ']' => closers.push((at, c)),
            _ => {}
        }
    }
    closers
}

/// The character that an escape such as `\n` stands for.
fn read_escape(escape: &str) -> Result<char, ProblemKind> {
    let body = &escape[1..];
    Ok(match body {
        "n" => '\n',
        "t" => '\t',
        "r" => '\r',
        "0" => '\0',
        "\"" => '"',
        "\\" => '\\',
        "{" => '{',
        "}" => '}',
        _ => match body.strip_prefix('u') {
            Some(code) => read_unicode_escape(code).map_err(ProblemKind::BadUnicodeEscape)?,
            None => return Err(ProblemKind::UnknownEscape),
        },
    })
}

/// Reads the part after `\u`. One to six hex digits cover all of Unicode.
fn read_unicode_escape(code: &str) -> Result<char, EscapeMistake> {
    let Some(inside) = code.strip_prefix('{') else {
        return Err(EscapeMistake::NoBraces);
    };
    let digits = inside.strip_suffix('}');
    let number = digits.unwrap_or(inside);
    if number.is_empty() {
        return Err(EscapeMistake::Empty);
    }
    if !number.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(EscapeMistake::NotHex);
    }
    if digits.is_none() {
        return Err(EscapeMistake::NoClosingBrace);
    }
    if number.len() > 6 {
        return Err(EscapeMistake::NoSuchCharacter);
    }
    (u32::from_str_radix(number, 16).ok())
        .and_then(char::from_u32)
        .ok_or(EscapeMistake::NoSuchCharacter)
}
