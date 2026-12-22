//! The parser turns tokens into a tree: `1 + 2 * 3` becomes a sum whose right
//! side is a product.
//!
//! # Recursive descent
//!
//! The grammar in `docs/SPEC.md` §10 has rules that contain each other: a
//! block contains statements, a statement contains expressions, and an
//! expression can contain a block. No finite automaton can follow that, because
//! it can't remember how deep it is. So each rule of the grammar is a function
//! here, the functions call each other like the rules do, and the call stack
//! does the remembering. This is a pushdown automaton again, like the lexer,
//! but with Rust's own stack.
//!
//! Operators are the exception. A grammar rule for each level of precedence
//! works, but a loop that compares numbers is shorter. See `expressions`.
//!
//! # Mistakes
//!
//! A parser that stops at the first mistake is annoying, and one that stumbles
//! on reports nonsense. These rules keep it helpful:
//!
//! 1. Brackets are matched before parsing starts, and repaired if needed (see
//!    `brackets`). So there is always a safe place to go on: the end of the
//!    group we are in.
//! 2. If it is clear what was meant, such as `x++`, report it and go on as if
//!    it had been written the right way.
//! 3. Otherwise note in [`Parser::stuck`] where we are, and return an error
//!    node. Nothing else is reported at that place. The code that reads a list
//!    or a block skips to the next comma or line, and goes on from there.

mod brackets;
mod errors;
mod expressions;
mod items;
mod patterns;
mod statements;
mod types;

use nawia_diagnostics::{Diagnostic, Edit, Span};

use crate::ast::{Block, Program};
use crate::habits::{self, Found};
use crate::{Comment, Token, TokenKind, lexer};
pub use errors::PARSER_CODES;

/// What the parser found in a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    /// The tree. Parts that make no sense are error nodes.
    pub program: Program,
    /// The comments in order. Nothing in the tree refers to them.
    pub comments: Vec<Comment>,
    /// What is wrong, in the order of the file. It includes the mistakes that
    /// the lexer found.
    pub diagnostics: Vec<Diagnostic>,
}

/// What the parser found in one input of an interactive session.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedInput {
    /// The functions, structs and enums in it.
    pub program: Program,
    /// The statements in it, with the last expression as the value.
    pub code: Block,
    /// What is wrong, in the order of the text.
    pub diagnostics: Vec<Diagnostic>,
}

/// Reads a source text. Works for every input, however broken.
pub fn parse(source: &str) -> Parsed {
    let (program, comments, diagnostics) = read(source, |parser| parser.program());
    Parsed {
        program,
        comments,
        diagnostics,
    }
}

/// Reads one input of an interactive session. It can have declarations as well
/// as statements, which don't need a function around them.
pub fn parse_input(source: &str) -> ParsedInput {
    let ((program, code), _, diagnostics) = read(source, |parser| parser.input());
    ParsedInput {
        program,
        code,
        diagnostics,
    }
}

/// Runs the parser. `rule` reads the whole text.
fn read<T>(source: &str, rule: impl Fn(&mut Parser) -> T) -> (T, Vec<Comment>, Vec<Diagnostic>) {
    let (mut tokens, comments, mut found) = lexer::scan(source);
    let reported: Vec<Span> = found.iter().map(|f| f.diagnostic.main.span).collect();

    let mut ordinary = Vec::new();
    let mut missing_braces = Vec::new();
    loop {
        let mut parser = Parser::new(source, tokens.clone(), &reported);
        parser.ordinary.clone_from(&ordinary);
        parser.may_retry = missing_braces.len() < MAX_RETRIES;
        let result = rule(&mut parser);

        // Sometimes the parser learns something that it needed to know at the
        // start. Then it reads the file again. That happens only a few times.
        if !parser.declared.is_empty() {
            ordinary.append(&mut parser.declared);
            continue;
        }
        if let Some((place, error)) = parser.missing_brace.take() {
            let brace = Token {
                kind: TokenKind::LeftBrace,
                span: error.diagnostic.main.span,
                newline_before: false,
            };
            match place {
                BracePlace::Before(index) => tokens.insert(index, brace),
                BracePlace::Replace(index) => tokens[index] = brace,
            }
            missing_braces.push(error);
            continue;
        }

        let muted = parser.muted;
        found.retain(|f| {
            let spot = f.diagnostic.main.span;
            !muted
                .iter()
                .any(|m| m.start <= spot.start && spot.end <= m.end)
        });
        found.append(&mut parser.found);
        found.append(&mut missing_braces);
        return (result, comments, habits::join(found));
    }
}

/// How often a missing `{` may start the parser again.
const MAX_RETRIES: usize = 8;

/// Where a missing `{` belongs in the tokens from the lexer.
enum BracePlace {
    Before(usize),
    /// Instead of this token, such as the `:` in `if a:`.
    Replace(usize),
}

/// How deep brackets, blocks and the like may be nested. Each level needs a few
/// calls, and a browser gives a program only 1 MB for its call stack. Code
/// written by people stays far below this.
const MAX_DEPTH: usize = 100;

/// How deep the tree may be. `a + b + c + ...` is read by a loop, but it still
/// gives a deep tree, and every later stage walks through that with recursion.
const MAX_HEIGHT: usize = 200;

struct Parser<'s> {
    source: &'s str,
    tokens: Vec<Token>,
    /// For each token that opens something, the index of the one that closes it.
    partners: Vec<usize>,
    /// For each token, its index in the tokens from the lexer.
    originals: Vec<usize>,
    /// The index of the next token.
    pos: usize,

    /// Whether a newline can end a statement here. Not inside `( )` and `[ ]`.
    newlines: bool,
    /// Whether a block comes after this expression, as in `if a { }`. Then a
    /// `{` most likely starts that block.
    before_block: bool,
    /// Whether this is the condition of a match arm, which ends with a `=>`.
    in_guard: bool,
    /// The last `a ? b : c` that was read.
    ternary: Option<Span>,
    /// Whether these are the values in the pattern of a variant.
    in_variant: bool,
    /// The `..` that was found among them.
    rest: Option<Span>,

    /// How many `nested` calls we are in.
    depth: usize,
    /// How deep the trees are that were finished in the current `nested` call.
    height: usize,
    /// Whether the depth is reported. Once is enough.
    is_too_deep: bool,

    found: Vec<Found>,
    /// Where the parser got lost. It must not report anything else there.
    stuck: Option<usize>,
    /// Where the last second statement on a line was found.
    split_at: Option<usize>,
    /// Spots that the lexer complained about, in order. An error at the same
    /// spot would be about the same mistake.
    reported: &'s [Span],
    /// Pieces of code that are one big mistake. What the lexer found in them
    /// is not worth mentioning.
    muted: Vec<Span>,
    /// The tokens before which a closing bracket was taken out.
    extra_closers: Vec<usize>,

    /// `null` and `not` are not keywords, so a program may use them as names.
    /// These are the ones it does use. For all others we explain what to write.
    ordinary: Vec<&'static str>,
    /// The ones that turned out to be declared in this run.
    declared: Vec<&'static str>,
    /// For each `}` that closed nothing, the index of the token behind it.
    extra_braces: Vec<usize>,
    /// Where a `{` should be added before the file is read again.
    missing_brace: Option<(BracePlace, Found)>,
    may_retry: bool,
    /// Declarations found inside functions. They are treated as if they were
    /// in the right place.
    misplaced: Vec<crate::ast::Item>,
}

impl<'s> Parser<'s> {
    fn new(source: &'s str, tokens: Vec<Token>, reported: &'s [Span]) -> Self {
        let balanced = brackets::balance(source, tokens);
        let mut parser = Parser {
            source,
            tokens: balanced.tokens,
            partners: balanced.partners,
            originals: balanced.originals,
            pos: 0,
            newlines: true,
            before_block: false,
            in_guard: false,
            ternary: None,
            in_variant: false,
            rest: None,
            depth: 0,
            height: 0,
            is_too_deep: false,
            found: Vec::new(),
            stuck: None,
            split_at: None,
            reported,
            muted: Vec::new(),
            extra_closers: balanced.extra_closers,
            ordinary: Vec::new(),
            declared: Vec::new(),
            extra_braces: balanced.extra_braces,
            missing_brace: None,
            may_retry: false,
            misplaced: Vec::new(),
        };
        for diagnostic in balanced.diagnostics {
            parser.report(diagnostic);
        }
        parser
    }

    // Looking at tokens.

    fn peek(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    /// The token after the next one, and so on.
    fn peek_at(&self, distance: usize) -> &TokenKind {
        let index = (self.pos + distance).min(self.tokens.len() - 1);
        &self.tokens[index].kind
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }

    fn text(&self) -> &'s str {
        self.slice(self.span())
    }

    fn slice(&self, span: Span) -> &'s str {
        &self.source[span.start..span.end]
    }

    /// Whether a newline before the next token ends the statement, if the
    /// code up to here is complete.
    fn at_line_start(&self) -> bool {
        self.newlines && self.tokens[self.pos].newline_before
    }

    /// Whether the token at this distance is on the same line as the one
    /// before it.
    fn same_line(&self, distance: usize) -> bool {
        (self.tokens.get(self.pos + distance)).is_some_and(|token| !token.newline_before)
    }

    /// Whether the token at this distance touches the one before it.
    fn touches(&self, distance: usize) -> bool {
        let index = self.pos + distance;
        index > 0
            && index < self.tokens.len()
            && self.tokens[index - 1].span.end == self.tokens[index].span.start
    }

    /// Where the last token that was read ends.
    fn previous_end(&self) -> usize {
        match self.pos {
            0 => 0,
            pos => self.tokens[pos - 1].span.end,
        }
    }

    /// From `start` to the last token that was read. If nothing was read, it is
    /// the empty spot where something is missing.
    fn since(&self, start: usize) -> Span {
        let end = self.previous_end();
        Span::new(start.min(end), end)
    }

    /// Where something is missing: right after the code that was read.
    fn here(&self) -> Span {
        Span::at(self.previous_end())
    }

    // Moving on.

    /// Steps over a token and returns its span. Groups end only in `group`.
    fn bump(&mut self) -> Span {
        let span = self.span();
        if *self.peek() != TokenKind::Eof {
            self.pos += 1;
        }
        span
    }

    fn eat(&mut self, kind: &TokenKind) -> Option<Span> {
        (self.peek() == kind).then(|| self.bump())
    }

    /// Reads `kind`. If one of `instead` is there, it was meant to be `kind`.
    /// Returns whether it is fine to go on.
    fn expect(
        &mut self,
        kind: &TokenKind,
        symbol: &str,
        wanted: &str,
        instead: &[TokenKind],
    ) -> bool {
        if self.eat(kind).is_some() {
            return true;
        }
        if instead.contains(self.peek()) && !self.at_line_start() {
            let mut error = errors::wrong_symbol(self.span(), self.text(), symbol);
            // `2: a` becomes `2 => a`.
            if self.touches(0) {
                error.help[0].edits[0].replacement = format!(" {symbol}");
            }
            self.report(error);
            self.bump();
            return true;
        }
        self.unexpected(wanted);
        false
    }

    /// Steps over one token, or over a whole group or string. Stays where it is
    /// at the end of the group around it.
    fn skip_one(&mut self) {
        if self.peek().is_closer() {
            return;
        }
        match self.partners[self.pos] {
            0 => self.pos += 1,
            partner => self.pos = partner + 1,
        }
    }

    /// Skips to the next line, or to the end of the group.
    fn skip_line(&mut self) {
        while !self.peek().is_closer() && !self.tokens[self.pos].newline_before {
            self.skip_one();
        }
    }

    /// Skips to the next comma at this level and over it. In a group where
    /// newlines count, the next line will do as well.
    fn skip_to_comma(&mut self) {
        while !self.peek().is_closer() && !self.at_line_start() {
            if self.eat(&TokenKind::Comma).is_some() {
                return;
            }
            self.skip_one();
        }
    }

    // Reporting.

    fn report(&mut self, diagnostic: Diagnostic) {
        self.add(diagnostic, None);
    }

    /// Reports something that people do again and again, so that it gives only
    /// one error. `which` tells different habits with the same code apart.
    fn report_habit(&mut self, diagnostic: Diagnostic, which: &str) {
        self.add(diagnostic, Some(which.to_string()));
    }

    fn add(&mut self, diagnostic: Diagnostic, habit: Option<String>) {
        if self.stuck != Some(self.pos) && !self.is_reported(diagnostic.main.span) {
            self.found.push(Found { diagnostic, habit });
        }
    }

    /// Reports an error that says everything there is to say about `span`.
    fn report_instead(&mut self, diagnostic: Diagnostic, habit: Option<String>, span: Span) {
        self.muted.push(span);
        self.found.push(Found { diagnostic, habit });
    }

    /// Whether the lexer already complained about this spot.
    fn is_reported(&self, span: Span) -> bool {
        let after = (self.reported).partition_point(|r| r.start <= span.end);
        self.reported[..after].last().is_some_and(|r| {
            r.end > span.start && r.start < span.end
                || span.is_empty() && r.end >= span.start
                || r.start == span.start
        })
    }

    /// Reports that `wanted` should be here, and notes that we are stuck.
    fn unexpected(&mut self, wanted: &str) {
        let token = &self.tokens[self.pos];
        // A bracket was added or taken out here. That is reported, and it may
        // well be why something is missing.
        let was_added = token.kind.is_closer() && token.span.is_empty();
        if was_added && token.kind != TokenKind::Eof || self.extra_closers.contains(&self.pos) {
            self.stuck = Some(self.pos);
            return;
        }
        let error = if token.newline_before || token.kind.is_closer() {
            let previous = self.pos.checked_sub(1).map(|index| &self.tokens[index]);
            let after = previous
                .filter(|token| !token.span.is_empty() && token.span.len() <= 30)
                .filter(|token| token.kind != TokenKind::StringEnd)
                .map(|token| self.slice(token.span));
            errors::missing(wanted, after, self.previous_end())
        } else {
            let error = errors::unexpected(&self.describe(), wanted, token.span);
            // `f(1, , 2)` and `[, 1]`
            let before = self
                .pos
                .checked_sub(1)
                .map(|index| &self.tokens[index].kind);
            let is_extra = token.kind == TokenKind::Comma
                && matches!(
                    before,
                    Some(TokenKind::Comma | TokenKind::LeftParen | TokenKind::LeftBracket)
                );
            match (is_extra, self.tokens.get(self.pos + 1)) {
                // The space behind the comma goes with it.
                (true, Some(next)) if !next.newline_before => {
                    let extra = Span::new(token.span.start, next.span.start);
                    error.with_fix("leave out this comma", vec![Edit::new(extra, "")])
                }
                (true, _) => {
                    error.with_fix("leave out this comma", vec![Edit::new(token.span, "")])
                }
                (false, _) => error,
            }
        };
        self.give_up(error);
    }

    /// Reports an error from which we don't know how to go on.
    fn give_up(&mut self, error: Diagnostic) {
        self.report(error);
        self.stuck = Some(self.pos);
    }

    /// The next token in words.
    fn describe(&self) -> String {
        let text = self.text();
        match self.peek() {
            TokenKind::StringStart => "a string".to_string(),
            TokenKind::Int(_) | TokenKind::Float(_) | TokenKind::BadNumber => {
                format!("the number `{text}`")
            }
            TokenKind::Lower | TokenKind::Upper => format!("the name `{text}`"),
            _ => format!("`{text}`"),
        }
    }

    // Groups and lists.

    /// Reads a bracket, what is in it, and its partner. Afterwards we are
    /// always behind the partner, whatever happened inside.
    fn group<T>(&mut self, newlines: bool, inside: impl FnOnce(&mut Self) -> T) -> T {
        let end = self.partners[self.pos];
        let outer = (self.newlines, self.before_block, self.in_guard);
        self.bump();
        (self.newlines, self.before_block, self.in_guard) = (newlines, false, false);
        let result = inside(self);
        (self.newlines, self.before_block, self.in_guard) = outer;
        if self.pos != end {
            let closer = brackets::closer_text(&self.tokens[end].kind);
            self.unexpected(&format!("`{closer}`"));
        }
        self.pos = end + 1;
        result
    }

    /// Reads a group of things with commas between them. `habit` names lists in
    /// which people often use newlines instead of commas.
    fn list<T>(
        &mut self,
        newlines: bool,
        wanted: &str,
        habit: Option<&str>,
        mut item: impl FnMut(&mut Self) -> T,
    ) -> Vec<T> {
        let end = self.partners[self.pos];
        let closer = brackets::closer_text(&self.tokens[end].kind);
        self.group(newlines, |p| {
            let mut items = Vec::new();
            while !p.peek().is_closer() {
                if *p.peek() == TokenKind::Comma {
                    // `A(, B`: the missing bracket is the only mistake.
                    let was_unclosed = p.tokens[end].span.is_empty();
                    if !items.is_empty() || !was_unclosed {
                        p.unexpected(wanted);
                    }
                    p.bump();
                    continue;
                }
                let before = p.pos;
                items.push(item(p));
                if p.eat(&TokenKind::Comma).is_some() || p.peek().is_closer() {
                    continue;
                }
                let starts_item =
                    p.peek().starts_expression() || brackets::starts_declaration(&p.tokens, p.pos);
                if p.stuck != Some(p.pos) && p.pos > before && starts_item {
                    let error = errors::missing_comma(p.previous_end());
                    match habit {
                        Some(habit) if p.at_line_start() => p.report_habit(error, habit),
                        _ => p.report(error),
                    }
                    continue;
                }
                p.unexpected(&format!("`,` or `{closer}`"));
                if p.pos == before {
                    p.skip_one();
                }
                p.skip_to_comma();
            }
            items
        })
    }

    /// Runs a part of the parser that may contain itself, and keeps track of
    /// how deep we are. Too deep gives an error and the value of `fallback`.
    fn nested<T>(
        &mut self,
        fallback: impl FnOnce(Span) -> T,
        parse: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if self.depth >= MAX_DEPTH {
            self.report_depth(self.span());
            self.skip_one();
            while !self.at_line_start()
                && !self.peek().is_closer()
                && *self.peek() != TokenKind::Comma
            {
                self.skip_one();
            }
            self.stuck = Some(self.pos);
            return fallback(self.here());
        }
        let before = std::mem::take(&mut self.height);
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        self.height = before.max(self.height + 1);
        result
    }

    /// Notes that the tree grew by one level without a `nested` call, as in
    /// `a + b + c`. Returns whether it is too deep now.
    fn grow(&mut self) -> bool {
        self.height += 1;
        if self.depth + self.height < MAX_HEIGHT {
            return false;
        }
        self.report_depth(self.span());
        self.height = 0;
        true
    }

    fn report_depth(&mut self, span: Span) {
        if !std::mem::replace(&mut self.is_too_deep, true) {
            self.report(errors::too_deep(span));
        }
    }
}

#[cfg(test)]
mod tests;
