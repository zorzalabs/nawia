//! Patterns in a `match`.

use nawia_diagnostics::{Edit, Span};

use super::{Parser, errors};
use crate::TokenKind;
use crate::ast::{ExprKind, Name, Pattern, PatternKind, StringPart};

impl Parser<'_> {
    /// Whether the next token can start a pattern.
    pub(super) fn starts_pattern(&self) -> bool {
        use TokenKind::*;
        matches!(
            self.peek(),
            Underscore
                | Lower
                | Upper
                | True
                | False
                | Int(_)
                | Float(_)
                | BadNumber
                | Minus
                | StringStart
        )
    }

    pub(super) fn pattern(&mut self) -> Pattern {
        self.nested(broken, |p| {
            let start = p.span().start;
            if *p.peek() == TokenKind::Pipe {
                let why = "A `|` stands only between two patterns.";
                p.report(errors::not_needed(p.span(), "|", why));
                p.bump();
            }
            let mut patterns = vec![p.single_pattern()];
            loop {
                if *p.peek() == TokenKind::OrOr {
                    p.report(errors::wrong_symbol(p.span(), "||", "|"));
                } else if *p.peek() != TokenKind::Pipe {
                    break;
                }
                p.bump();
                patterns.push(p.single_pattern());
            }
            match (patterns.pop(), patterns.is_empty()) {
                (Some(only), true) => only,
                (last, _) => {
                    patterns.extend(last);
                    Pattern {
                        span: patterns[0].span.to(p.since(start)),
                        kind: PatternKind::Or(patterns),
                    }
                }
            }
        })
    }

    fn single_pattern(&mut self) -> Pattern {
        let start = self.span().start;
        let kind = match self.peek() {
            TokenKind::Underscore => {
                self.bump();
                PatternKind::Wildcard
            }
            TokenKind::True | TokenKind::False => {
                let value = *self.peek() == TokenKind::True;
                self.bump();
                PatternKind::Bool(value)
            }
            TokenKind::Upper => self.upper_pattern(),
            // `circle(r)`
            TokenKind::Lower if *self.peek_at(1) == TokenKind::LeftParen && self.same_line(1) => {
                self.upper_pattern()
            }
            TokenKind::Lower => {
                let name = self.text().to_string();
                self.bump();
                self.declare(&name);
                PatternKind::Name(name)
            }
            TokenKind::StringStart => match self.string_pattern() {
                Some(text) => PatternKind::String(text),
                None => PatternKind::Error,
            },
            TokenKind::Int(_) | TokenKind::Float(_) | TokenKind::BadNumber | TokenKind::Minus => {
                match self.number_pattern() {
                    Some(value) => return self.range_pattern(start, value),
                    None => PatternKind::Error,
                }
            }
            TokenKind::LeftParen | TokenKind::LeftBracket => {
                let (title, label) = match self.peek() {
                    TokenKind::LeftParen => (
                        "a pattern has no parentheses of its own",
                        "this is not a pattern",
                    ),
                    _ => ("an array can't be matched", "this is not a pattern"),
                };
                let array_help = "look at the parts of the array instead, for example with \
                                  `first`, which gives an `Option`";
                let paren_help = "to look at two values, use one `match` inside the other. \
                                  Alternatives need no parentheses: `A | B`";
                let help = match self.peek() {
                    TokenKind::LeftParen => paren_help,
                    _ => array_help,
                };
                self.skip_one();
                let error = errors::bad_pattern(self.since(start), title, label);
                self.report(error.with_help(help));
                PatternKind::Error
            }
            // `Circle(..)` and `Circle(center, ..)`
            TokenKind::DotDot
                if self.in_variant
                    && (self.peek_at(1).is_closer() || *self.peek_at(1) == TokenKind::Comma) =>
            {
                self.rest = Some(self.span());
                self.bump();
                PatternKind::Wildcard
            }
            TokenKind::DotDot | TokenKind::DotDotEqual => {
                self.open_range();
                self.bump();
                if matches!(self.peek(), TokenKind::Int(_) | TokenKind::Minus) {
                    self.number_pattern();
                }
                PatternKind::Error
            }
            TokenKind::Else => {
                let error = errors::unexpected("`else`", "a pattern", self.span());
                let edits = vec![Edit::new(self.span(), "_")];
                self.report(error.with_fix("for all other cases, write `_`", edits));
                self.bump();
                PatternKind::Wildcard
            }
            // Reported by the lexer.
            TokenKind::Unknown => {
                self.bump();
                if self.starts_pattern() && self.same_line(0) {
                    return self.nested(broken, Self::single_pattern);
                }
                PatternKind::Error
            }
            _ => {
                self.unexpected("a pattern");
                return broken(self.here());
            }
        };
        let span = self.since(start);
        // `"a".."z"`
        if matches!(self.peek(), TokenKind::DotDot | TokenKind::DotDotEqual) {
            let is_broken = matches!(kind, PatternKind::Error);
            self.bump();
            if !self.peek().is_closer() && *self.peek() != TokenKind::FatArrow {
                self.skip_one();
            }
            if !is_broken {
                self.range_of_others(start);
            }
            return broken(self.since(start));
        }
        Pattern { kind, span }
    }

    /// Reports `"a".."z"` and `1..max`.
    fn range_of_others(&mut self, start: usize) {
        let title = "a range in a pattern needs two numbers";
        let error = errors::bad_pattern(self.since(start), title, "not both are numbers")
            .with_explanation("They have to be written as whole numbers, as in `1..10`.")
            .with_help("for anything else, use a condition: `n if n > least => ...`");
        self.report(error);
    }

    /// Reports the `..` in `Circle(..)`.
    fn rest_in_variant(&mut self, rest: Span, name: &str) {
        let title = "`..` can't stand for the values of a variant";
        let error = errors::bad_pattern(rest, title, "this skips values")
            .with_explanation(
                "A pattern for a variant has a place for each of its values. Only the pattern \
                 for a struct can leave fields out with `..`, because they have names.",
            )
            .with_help(format!(
                "write a `_` for each value that isn't needed, as in `{name}(_, _)` for two"
            ));
        self.report(error);
    }

    fn open_range(&mut self) {
        let title = "a range in a pattern needs a number on both sides";
        let error = errors::bad_pattern(self.span(), title, "one of them is missing");
        self.report(error.with_help("for no limit, use a condition: `n if n >= 5 => ...`"));
    }

    /// Reads a whole number with its sign. `None` means that it is broken, and
    /// that this is reported.
    fn number_pattern(&mut self) -> Option<i64> {
        let minus = self.eat(&TokenKind::Minus).is_some();
        let span = self.span();
        let value = match self.peek() {
            &TokenKind::Int(value) => {
                let value = match minus {
                    true => 0i64.checked_sub_unsigned(value),
                    false => i64::try_from(value).ok(),
                };
                if value.is_none() {
                    self.report(crate::lexer::int_too_big(span, self.text()));
                }
                value
            }
            TokenKind::Float(_) => {
                let title = "a pattern can't be a Float";
                let error = errors::bad_pattern(span, title, "this is a Float")
                    .with_explanation(
                        "Calculations with Floats are rounded, so two of them are rarely exactly \
                         equal.",
                    )
                    .with_help("compare with a condition: `x if x < 0.5 => ...`");
                self.report(error);
                None
            }
            TokenKind::BadNumber => None,
            _ => {
                self.unexpected("a number");
                return None;
            }
        };
        self.bump();
        value
    }

    /// Reads the rest of `1..10`, if it is there.
    fn range_pattern(&mut self, start: usize, first: i64) -> Pattern {
        let inclusive = *self.peek() == TokenKind::DotDotEqual;
        if !inclusive && *self.peek() != TokenKind::DotDot {
            return Pattern {
                kind: PatternKind::Int(first),
                span: self.since(start),
            };
        }
        let kind = match self.peek_at(1) {
            TokenKind::Int(_) | TokenKind::Minus | TokenKind::Float(_) | TokenKind::BadNumber => {
                self.bump();
                self.number_pattern().map(|end| PatternKind::Range {
                    start: first,
                    end,
                    inclusive,
                })
            }
            TokenKind::Lower => {
                self.bump();
                self.bump();
                self.range_of_others(start);
                None
            }
            _ => {
                self.open_range();
                self.bump();
                None
            }
        };
        Pattern {
            kind: kind.unwrap_or(PatternKind::Error),
            span: self.since(start),
        }
    }

    /// Reads a string without code in it.
    fn string_pattern(&mut self) -> Option<String> {
        let start = self.span();
        let outer = std::mem::replace(&mut self.newlines, false);
        let string = self.string();
        self.newlines = outer;
        let ExprKind::String(mut parts) = string else {
            return None;
        };
        match (parts.pop(), parts.is_empty()) {
            (None, _) => Some(String::new()),
            (Some(StringPart::Text(text)), true) => Some(text),
            _ => {
                let span = self.since(start.start);
                let title = "a pattern can't have code in it";
                let error = errors::bad_pattern(span, title, "this string has a `{ }` part")
                    .with_help("compare with a condition: `text if text == \"{name}!\" => ...`");
                self.report(error);
                None
            }
        }
    }

    /// Reads `Circle(p, r)`, `Json.Null` or `Point { x, y }`.
    fn upper_pattern(&mut self) -> PatternKind {
        let mut name = self.type_name("a variant");
        let mut enum_name = None;
        if *self.peek() == TokenKind::Dot && *self.peek_at(1) == TokenKind::Upper {
            self.bump();
            enum_name = Some(std::mem::replace(&mut name, self.type_name("a variant")));
        }
        if self.at_line_start() {
            return PatternKind::Variant {
                enum_name,
                name,
                args: Vec::new(),
            };
        }
        if *self.peek() == TokenKind::LeftBrace && enum_name.is_none() {
            return self.struct_pattern(name);
        }
        let mut args = Vec::new();
        if *self.peek() == TokenKind::LeftParen {
            let start = self.span().start;
            let is_empty = self.peek_at(1).is_closer();
            let outer = (
                std::mem::replace(&mut self.in_variant, true),
                self.rest.take(),
            );
            args = self.list(false, "a pattern", None, Self::pattern);
            let rest = std::mem::replace(&mut self.rest, outer.1);
            self.in_variant = outer.0;
            if is_empty {
                self.empty_parentheses(start);
            }
            // The checker can't count the values of this one.
            if let Some(rest) = rest {
                self.rest_in_variant(rest, &name.text);
                return PatternKind::Error;
            }
        }
        PatternKind::Variant {
            enum_name,
            name,
            args,
        }
    }

    fn struct_pattern(&mut self, name: Name) -> PatternKind {
        let mut rest = false;
        let fields = self.list(true, "a field", None, |p| {
            if *p.peek() == TokenKind::DotDot {
                p.bump();
                rest = true;
                if *p.peek() == TokenKind::Comma {
                    let comma = p.span();
                    let error = errors::bad_pattern(comma, "`..` has to come last", "not needed")
                        .with_explanation("It stands for all the fields that weren't named.");
                    let is_last = p.peek_at(1).is_closer();
                    p.report(match is_last {
                        true => error.with_fix("leave it out", vec![Edit::new(comma, "")]),
                        false => error.with_help("move `..` to the end"),
                    });
                }
                return None;
            }
            let field = p.value_name("the name of a field");
            if field.is_missing() {
                return None;
            }
            let pattern = match p.peek() {
                kind if kind.is_closer() || *kind == TokenKind::Comma => {
                    p.declare(&field.text);
                    None
                }
                _ => {
                    let instead = [TokenKind::Equal, TokenKind::FatArrow];
                    match p.expect(&TokenKind::Colon, ":", "a `:` with a pattern", &instead) {
                        true => Some(p.pattern()),
                        false => Some(broken(p.here())),
                    }
                }
            };
            Some((field, pattern))
        });
        PatternKind::Struct {
            name,
            fields: fields.into_iter().flatten().collect(),
            rest,
        }
    }
}

fn broken(span: Span) -> Pattern {
    Pattern {
        kind: PatternKind::Error,
        span,
    }
}
