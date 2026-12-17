//! Numbers.
//!
//! A number is a good example of a finite automaton. Double boxes are states
//! where the number may end:
//!
//! ```text
//!           digit, _           digit, _                digit, _
//!            ┌───┐              ┌───┐                   ┌───┐
//!            ▼   │              ▼   │                   ▼   │
//! ─▶ digit ╔═══════╗  . digit ╔══════════╗  e digit  ╔══════════╗
//!          ║ whole ║ ───────▶ ║ fraction ║ ────────▶ ║ exponent ║
//!          ╚═══════╝          ╚══════════╝  e± digit ╚══════════╝
//!              │                  e digit, e± digit       ▲
//!              └──────────────────────────────────────────┘
//! ```
//!
//! A step such as `. digit` needs both characters. That is why `0..10` is a
//! range and `1.to_float()` a call: the point isn't followed by a digit, so it
//! doesn't belong to the number.

use nawia_diagnostics::{Edit, Span};

use super::Lexer;
use super::characters::{is_name_continue, is_name_start};
use super::errors::{NumberMistake, ProblemKind};
use crate::TokenKind;

/// The size of the smallest `Int`, -2^63. It is one more than the biggest one.
const MAX_MAGNITUDE: u64 = 1 << 63;

impl Lexer<'_> {
    pub(super) fn number(&mut self) {
        let start = self.pos;
        if self.byte_at(start) == b'0'
            && let prefix @ (b'x' | b'X' | b'b' | b'B' | b'o' | b'O') = self.byte_at(start + 1)
        {
            return self.prefixed_number(prefix);
        }

        // State "whole".
        self.eat_digits();
        let mut is_float = false;
        // To state "fraction".
        if self.byte_at(self.pos) == b'.' && self.byte_at(self.pos + 1).is_ascii_digit() {
            is_float = true;
            self.pos += 1;
            self.eat_digits();
        }
        // To state "exponent".
        if matches!(self.byte_at(self.pos), b'e' | b'E') {
            let sign = matches!(self.byte_at(self.pos + 1), b'+' | b'-') as usize;
            if self.byte_at(self.pos + 1 + sign).is_ascii_digit() {
                is_float = true;
                self.pos += 1 + sign;
                self.eat_digits();
            }
        }

        // The number ends here. What comes next shows whether that's right.
        let end = self.pos;
        let next = self.peek();
        if next.is_some_and(is_name_continue) {
            self.eat_while(is_name_continue);
            let mistake = match &self.source[end..self.pos] {
                "e" | "E" => NumberMistake::NoExponent,
                _ => NumberMistake::LettersAfter,
            };
            return self.bad_number(start, mistake, Span::new(end, self.pos));
        }
        if next == Some('.') {
            let after = self.char_at(end + 1);
            if is_float && after.is_some_and(|c| c.is_ascii_digit()) {
                while self.byte_at(self.pos) == b'.' && self.byte_at(self.pos + 1).is_ascii_digit()
                {
                    self.pos += 1;
                    self.eat_while(is_name_continue);
                }
                let point = Span::new(end, end + 1);
                return self.bad_number(start, NumberMistake::TwoPoints, point);
            }
            if !is_float && !after.is_some_and(|c| c == '.' || is_name_start(c)) {
                self.pos += 1;
                let mistake = NumberMistake::NothingAfterPoint;
                let fix = vec![Edit::new(Span::at(self.pos), "0")];
                self.number_problem(start, mistake, Span::new(end, self.pos), fix);
                return self.finish_number(start, true);
            }
        }
        self.check_underscores(start, start, 10);
        self.finish_number(start, is_float);
    }

    /// Whether the point we are at starts a number such as `.5`. In `x.5` and
    /// `0...5` it doesn't.
    pub(super) fn is_number_without_start(&self) -> bool {
        let touches_the_token_before = self.tokens.last().is_some_and(|token| {
            use TokenKind::{Dot, DotDot, DotDotEqual};
            token.span.end == self.pos
                && (token.kind.ends_expression()
                    || matches!(token.kind, Dot | DotDot | DotDotEqual))
        });
        self.byte_at(self.pos + 1).is_ascii_digit() && !touches_the_token_before
    }

    pub(super) fn number_without_start(&mut self) {
        let start = self.pos;
        self.pos += 1;
        self.eat_digits();
        let mistake = NumberMistake::NothingBeforePoint;
        let fix = vec![Edit::new(Span::at(start), "0")];
        self.number_problem(start, mistake, Span::new(start, start + 1), fix);
        self.finish_number(start, true);
    }

    /// Reads `0xff` and `0b1010`, and `0o17` to explain that it doesn't exist.
    fn prefixed_number(&mut self, prefix: u8) {
        let start = self.pos;
        let digits_start = start + 2;
        self.pos = digits_start;
        self.eat_while(is_name_continue);
        let span = Span::new(start, self.pos);
        let digits = &self.source[digits_start..self.pos];
        let value = |radix| {
            let value = u64::from_str_radix(&digits.replace('_', ""), radix).ok();
            value.filter(|&value| value <= MAX_MAGNITUDE)
        };
        let radix = match prefix {
            b'x' | b'X' => 16,
            b'b' | b'B' => 2,
            _ => {
                let fix = value(8).map(|value| Edit::new(span, value.to_string()));
                self.number_problem(start, NumberMistake::Octal, span, Vec::from_iter(fix));
                let kind = value(8).map_or(TokenKind::BadNumber, TokenKind::Int);
                return self.push(kind, span);
            }
        };

        if digits.chars().all(|c| c == '_') {
            let spot = Span::new(start, digits_start);
            return self.bad_number(start, NumberMistake::NoDigits { radix }, spot);
        }
        let mut characters = digits.char_indices();
        if let Some((at, c)) = characters.find(|&(_, c)| c != '_' && !c.is_digit(radix)) {
            let at = digits_start + at;
            let spot = Span::new(at, at + c.len_utf8());
            return self.bad_number(start, NumberMistake::WrongDigit { radix }, spot);
        }

        if prefix.is_ascii_uppercase() {
            let letter = Span::new(start + 1, digits_start);
            let fix = vec![Edit::new(letter, (prefix as char).to_ascii_lowercase())];
            self.number_problem(start, NumberMistake::UppercasePrefix, letter, fix);
        }
        self.check_underscores(start, digits_start, radix);
        let value = value(radix);
        if value.is_none() {
            self.problem(ProblemKind::NumberTooBig { is_float: false }, span);
        }
        self.push(value.map_or(TokenKind::BadNumber, TokenKind::Int), span);
    }

    /// Adds the token for a number whose text is fine.
    fn finish_number(&mut self, start: usize, is_float: bool) {
        let span = Span::new(start, self.pos);
        let text = self.source[start..self.pos].replace('_', "");
        let kind = if is_float {
            // Rust rounds to the nearest Float, as the spec wants.
            let value = text.parse().ok().filter(|value: &f64| value.is_finite());
            value.map(TokenKind::Float)
        } else {
            let value = text.parse().ok().filter(|&value| value <= MAX_MAGNITUDE);
            value.map(TokenKind::Int)
        };
        if kind.is_none() {
            self.problem(ProblemKind::NumberTooBig { is_float }, span);
        }
        self.push(kind.unwrap_or(TokenKind::BadNumber), span);
    }

    /// An `_` has to stand between two digits. Reports the first one that
    /// doesn't, with a fix for all of them.
    fn check_underscores(&mut self, start: usize, digits_start: usize, radix: u32) {
        let is_digit = |offset: usize| (self.byte_at(offset) as char).is_digit(radix);
        let misplaced: Vec<Span> = (digits_start..self.pos)
            .filter(|&at| self.byte_at(at) == b'_')
            .filter(|&at| at == digits_start || !is_digit(at - 1) || !is_digit(at + 1))
            .map(|at| Span::new(at, at + 1))
            .collect();
        if let Some(&first) = misplaced.first() {
            let fix = misplaced.iter().map(|&at| Edit::new(at, "")).collect();
            self.number_problem(start, NumberMistake::Underscore, first, fix);
        }
    }

    fn eat_digits(&mut self) {
        self.eat_while(|c| c.is_ascii_digit() || c == '_');
    }

    /// Reports a number that we can't give a value.
    fn bad_number(&mut self, start: usize, mistake: NumberMistake, spot: Span) {
        self.number_problem(start, mistake, spot, Vec::new());
        self.push(TokenKind::BadNumber, Span::new(start, self.pos));
    }

    fn number_problem(&mut self, start: usize, mistake: NumberMistake, spot: Span, fix: Vec<Edit>) {
        let number = Span::new(start, self.pos);
        let kind = ProblemKind::BadNumber {
            number,
            mistake,
            fix,
        };
        self.problem(kind, spot);
    }
}
