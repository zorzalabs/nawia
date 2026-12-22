//! Expressions.
//!
//! # Precedence
//!
//! `1 + 2 * 3 == 7` has to be read as `(1 + (2 * 3)) == 7`. Each operator has a
//! level that says how strongly it holds on to its operands (the table is in
//! `docs/SPEC.md` §5). [`Parser::binary`] gets the lowest level it may read. It
//! reads an operand, and then as many operators as it can: for each one, the
//! right side is read by the same function, but only with stronger operators.
//! A weaker one ends the loop and is left to the caller, which then uses
//! everything read so far as its left side. This idea is called *Pratt
//! parsing* or *precedence climbing*.
//!
//! For `1 + 2 * 3 == 7`:
//!
//! | Call | Reads | Stops at |
//! |---|---|---|
//! | `binary(1)` | `1`, then `+` | |
//! | └ `binary(6)` | `2`, then `*` | |
//! | &nbsp;&nbsp;└ `binary(7)` | `3` | `==`, which is weaker |
//! | `binary(1)` | has `1 + (2 * 3)`, then `==` | |
//! | └ `binary(5)` | `7` | the end |

use nawia_diagnostics::{Edit, Span};

use super::items::FUNCTION_WORDS;
use super::statements::assign_operator;
use super::{Parser, errors};
use crate::TokenKind;
use crate::ast::*;

/// The level of the comparisons, which can't be chained.
const COMPARE: u8 = 4;
/// The level of the weakest operator.
const WEAKEST: u8 = 2;

/// The operator that a token stands for, and its level.
fn binary_operator(kind: &TokenKind) -> Option<(BinaryOp, u8)> {
    Some(match kind {
        TokenKind::Star => (BinaryOp::Multiply, 6),
        TokenKind::Slash => (BinaryOp::Divide, 6),
        TokenKind::Percent => (BinaryOp::Remainder, 6),
        TokenKind::Plus => (BinaryOp::Add, 5),
        TokenKind::Minus => (BinaryOp::Subtract, 5),
        TokenKind::Less => (BinaryOp::Less, COMPARE),
        TokenKind::LessEqual => (BinaryOp::LessEqual, COMPARE),
        TokenKind::Greater => (BinaryOp::Greater, COMPARE),
        TokenKind::GreaterEqual => (BinaryOp::GreaterEqual, COMPARE),
        TokenKind::EqualEqual => (BinaryOp::Equal, COMPARE),
        TokenKind::BangEqual => (BinaryOp::NotEqual, COMPARE),
        TokenKind::AndAnd => (BinaryOp::And, 3),
        TokenKind::OrOr => (BinaryOp::Or, 2),
        _ => return None,
    })
}

fn error(parts: Vec<Expr>, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Error(parts),
        span,
    }
}

/// `a && b = c && d` was meant as `a && (b == c) && d`, and not as a
/// comparison of the two halves.
fn compare_inside(left: Expr, operator: Span, right: Expr) -> Expr {
    let is_logic = |op: BinaryOp| matches!(op, BinaryOp::And | BinaryOp::Or);
    match (left.kind, right.kind) {
        (
            ExprKind::Binary {
                op,
                op_span,
                left: first,
                right: inner,
            },
            kind,
        ) if is_logic(op) => {
            let span = right.span;
            let inner = compare_inside(*inner, operator, Expr { kind, span });
            join(*first, op, op_span, inner)
        }
        (
            kind,
            ExprKind::Binary {
                op,
                op_span,
                left: inner,
                right: last,
            },
        ) if is_logic(op) => {
            let span = left.span;
            let inner = compare_inside(Expr { kind, span }, operator, *inner);
            join(inner, op, op_span, *last)
        }
        (left_kind, right_kind) => {
            let left = Expr {
                kind: left_kind,
                span: left.span,
            };
            let right = Expr {
                kind: right_kind,
                span: right.span,
            };
            join(left, BinaryOp::Equal, operator, right)
        }
    }
}

impl Parser<'_> {
    /// Reads an expression that stands anywhere but at the start of a
    /// statement.
    pub(super) fn expr(&mut self) -> Expr {
        self.nested(
            |span| error(Vec::new(), span),
            |p| {
                let value = p.binary(WEAKEST);
                p.after_expression(value, false)
            },
        )
    }

    /// Reads an expression that could be the left side of an assignment.
    pub(super) fn statement_expression(&mut self) -> Expr {
        self.nested(
            |span| error(Vec::new(), span),
            |p| {
                let value = p.binary(WEAKEST);
                p.after_expression(value, true)
            },
        )
    }

    /// An expression that is missing or broken. It is already reported.
    pub(super) fn error_expr(&self) -> Expr {
        error(Vec::new(), self.here())
    }

    /// Reads the condition of an `if` or `while`, and the like. A block comes
    /// after it.
    pub(super) fn condition(&mut self) -> Expr {
        let outer = std::mem::replace(&mut self.before_block, true);
        let value = self.expr();
        self.before_block = outer;
        value
    }

    /// Reads what a `for` loop walks through. Only here can a range be used.
    pub(super) fn iterable(&mut self) -> Iterable {
        let outer = std::mem::replace(&mut self.before_block, true);
        let fallback = |span| Iterable::Value(error(Vec::new(), span));
        let iterable = self.nested(fallback, |p| {
            let start = p.binary(WEAKEST);
            let inclusive = *p.peek() == TokenKind::DotDotEqual;
            if inclusive || *p.peek() == TokenKind::DotDot {
                p.bump();
                let end = p.binary(WEAKEST);
                return Iterable::Range {
                    start,
                    end,
                    inclusive,
                };
            }
            Iterable::Value(p.after_expression(start, false))
        });
        self.before_block = outer;
        iterable
    }

    /// Handles things that can't follow an expression, but do in other
    /// languages. `may_assign` says that an assignment is fine here.
    fn after_expression(&mut self, left: Expr, may_assign: bool) -> Expr {
        if self.at_line_start() {
            return left;
        }
        // In `n > 1 ? a : b`, all of `n > 1` is the question. So the value is
        // not the comparison.
        let is_ternary = |span: Span| span.end == left.span.end;
        let left = match self.ternary.take().is_some_and(is_ternary) {
            true => {
                let span = left.span;
                error(vec![left], span)
            }
            false => left,
        };
        let operator = self.span();
        match self.peek() {
            TokenKind::DotDot | TokenKind::DotDotEqual => {
                self.report(errors::misplaced_range(operator));
                self.bump();
                let mut parts = vec![left];
                if self.peek().starts_expression() && !self.at_line_start() {
                    parts.push(self.binary(WEAKEST));
                }
                let start = parts[0].span.start;
                error(parts, self.since(start))
            }
            TokenKind::FatArrow if !self.in_guard => self.arrow(left),
            kind => {
                let Some(op) = assign_operator(kind).filter(|_| !may_assign) else {
                    return left;
                };
                let error_message = match op {
                    None => errors::assign_for_equal(operator),
                    Some(_) => errors::assign_in_expression(operator, self.text()),
                };
                self.report(error_message);
                self.bump();
                let right = self.binary(WEAKEST);
                match op {
                    None => {
                        let mut value = compare_inside(left, operator, right);
                        // Often there is another one: `a = 1 || b = 2`. Each
                        // one makes the tree deeper, so there is a limit.
                        for _ in 0..8 {
                            if *self.peek() != TokenKind::Equal {
                                break;
                            }
                            let operator = self.span();
                            self.report(errors::assign_for_equal(operator));
                            self.bump();
                            let right = self.binary(WEAKEST);
                            value = compare_inside(value, operator, right);
                        }
                        value
                    }
                    Some(_) => {
                        let span = left.span.to(right.span);
                        error(vec![left, right], span)
                    }
                }
            }
        }
    }

    /// `a => 5` for `>=` in a condition, and `x => x + 1` for a closure.
    fn arrow(&mut self, left: Expr) -> Expr {
        let arrow = self.span();
        if self.before_block {
            self.report(errors::wrong_symbol(arrow, "=>", ">="));
            self.bump();
            let right = self.binary(WEAKEST);
            return join(left, BinaryOp::GreaterEqual, arrow, right);
        }
        self.bump();
        let start = left.span.start;
        let params = closure_params(&left);
        for (name, _) in params.iter().flatten() {
            self.declare(&name.text);
        }
        let errors = self.found.len();
        let body = self.closure_body();
        let inner = self.found.split_off(errors);
        let edits = match &params {
            Some(params) => {
                let names: Vec<&str> = params.iter().map(|(n, _)| n.text.as_str()).collect();
                let head = Span::new(start, arrow.end);
                closure_edits(head, &names.join(", "), &body, self.is_block(&body))
            }
            None => Vec::new(),
        };
        self.report_habit(errors::foreign_closure(arrow, edits), "=>");
        self.found.extend(inner);
        let span = self.since(start);
        match params {
            Some(params) => closure(params, body, span),
            None => error(vec![left], span),
        }
    }

    /// Reads `|x, y| x + y`, which is a closure in Rust and Ruby.
    fn pipe_closure(&mut self) -> Expr {
        let open = self.span();
        let mut params = Vec::new();
        if *self.peek() == TokenKind::OrOr {
            self.bump();
        } else {
            self.bump();
            while *self.peek() == TokenKind::Lower {
                let name = self.value_name("a parameter");
                self.declare(&name.text);
                let ty = self.eat(&TokenKind::Colon).map(|_| self.ty());
                params.push((name, ty));
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
            if self.eat(&TokenKind::Pipe).is_none() {
                self.report(errors::foreign_closure(open, Vec::new()));
                self.stuck = Some(self.pos);
                return error(Vec::new(), self.since(open.start));
            }
        }
        let head = self.since(open.start);
        let inside = match head.len() {
            0..=2 => "",
            _ => self.slice(Span::new(head.start + 1, head.end - 1)),
        };
        let errors = self.found.len();
        let body = self.closure_body();
        let inner = self.found.split_off(errors);
        let edits = closure_edits(head, inside, &body, self.is_block(&body));
        self.report_habit(errors::foreign_closure(head, edits), "|");
        self.found.extend(inner);
        closure(params, body, self.since(open.start))
    }

    /// Reads the body of a closure from another language: a block, or only an
    /// expression.
    fn closure_body(&mut self) -> Block {
        if *self.peek() == TokenKind::LeftBrace {
            return self.block();
        }
        let value = self.expr();
        Block {
            span: value.span,
            statements: Vec::new(),
            value: Some(Box::new(value)),
        }
    }

    /// Whether a body already has braces.
    fn is_block(&self, body: &Block) -> bool {
        self.slice(body.span).starts_with('{')
            && (body.value.as_ref()).is_none_or(|value| value.span != body.span)
    }

    // Operators.

    /// The operator that comes next, and its level. Words such as `and` count
    /// too.
    fn peek_operator(&self) -> Option<(BinaryOp, u8)> {
        let kind = self.peek();
        if self.at_line_start() && *kind == TokenKind::Minus {
            return None;
        }
        if *kind != TokenKind::Lower {
            return binary_operator(kind);
        }
        let operator = match self.text() {
            "and" => (BinaryOp::And, 3),
            "or" => (BinaryOp::Or, 2),
            _ => return None,
        };
        // On a new line it could be a variable or function with this name.
        let next = self.peek_at(1);
        let starts_operand = self.same_line(1)
            && next.starts_expression()
            && !matches!(
                next,
                TokenKind::LeftParen | TokenKind::LeftBracket | TokenKind::Minus
            );
        (!self.at_line_start() || starts_operand).then_some(operator)
    }

    /// Reads operands with operators between them, as long as their level is
    /// at least `weakest`.
    fn binary(&mut self, weakest: u8) -> Expr {
        let mut left = self.prefix();
        loop {
            // A character that the lexer didn't know. Maybe it was meant as an
            // operator, so what comes after it is read as an operand.
            if *self.peek() == TokenKind::Unknown && !self.at_line_start() {
                self.bump();
                let span = left.span;
                let mut parts = vec![left];
                if self.peek().starts_expression() && self.same_line(0) {
                    parts.push(self.prefix());
                }
                left = error(parts, self.since(span.start));
                if self.grow() {
                    left = error(Vec::new(), left.span);
                }
                continue;
            }
            let Some((op, level)) = self.peek_operator() else {
                return left;
            };
            if level < weakest {
                return left;
            }
            if self.is_increment() {
                return self.increment_after(left);
            }
            if level == COMPARE {
                left = self.comparison(left);
            } else {
                let op_span = self.operator();
                let right = self.binary(level + 1);
                left = join(left, op, op_span, right);
            }
            if self.grow() {
                left = error(Vec::new(), left.span);
            }
        }
    }

    /// Steps over an operator, and reports it if it is from another language.
    fn operator(&mut self) -> Span {
        let span = self.span();
        let text = self.text();
        let fixed = match text {
            "and" => "&&",
            "or" => "||",
            _ => {
                self.bump();
                // `===`, `!==` and `<>`
                let second = self.span();
                let fixed = match (text, self.peek()) {
                    ("==", TokenKind::Equal) => "==",
                    ("!=", TokenKind::Equal) => "!=",
                    ("<", TokenKind::Greater) => "!=",
                    _ => return span,
                };
                if !self.touches(0) {
                    return span;
                }
                let span = span.to(second);
                let word = self.slice(span);
                let title = format!("Nawia has no operator `{word}`");
                self.report_habit(errors::foreign_word(span, word, &title, fixed), word);
                self.bump();
                return span;
            }
        };
        self.report_habit(errors::word_operator(span, text, fixed), text);
        self.bump();
        span
    }

    /// Reads the rest of a comparison. A second one right after it is a
    /// mistake, because it would compare a `Bool`.
    fn comparison(&mut self, first: Expr) -> Expr {
        let start = first.span.start;
        let mut parts = vec![first];
        let mut operators = Vec::new();
        while let Some((op, COMPARE)) = self.peek_operator() {
            let op = match (op, self.peek_at(1)) {
                (BinaryOp::Less, TokenKind::Greater) if self.touches(1) => BinaryOp::NotEqual,
                _ => op,
            };
            operators.push((op, self.operator()));
            parts.push(self.binary(COMPARE + 1));
        }
        if let [(op, op_span)] = operators[..]
            && let Some(right) = parts.pop()
            && let Some(left) = parts.pop()
        {
            return join(left, op, op_span, right);
        }
        let links: Vec<(Span, Span)> = (operators.iter().zip(&parts))
            .skip(1)
            .map(|(&(_, operator), middle)| (operator, middle.span))
            .collect();
        let span = self.since(start);
        let error_message = errors::chained_comparison(self.source, operators[0].1, &links, span);
        self.report(error_message);
        error(parts, span)
    }

    /// Whether `++` or `--` comes next, with nothing after it that could be an
    /// operand. `a--b` is fine: it means `a - (-b)`.
    fn is_increment(&self) -> bool {
        let sign = self.peek();
        if !matches!(sign, TokenKind::Plus | TokenKind::Minus)
            || self.peek_at(1) != sign
            || !self.touches(1)
        {
            return false;
        }
        let next = self.peek_at(2);
        !self.same_line(2) || next.is_closer() || *next == TokenKind::Comma
    }

    /// Whether the code at this offset is the start of a statement, so that it
    /// can become an assignment.
    fn starts_a_statement(&self, offset: usize) -> bool {
        let index = self.tokens.partition_point(|t| t.span.start < offset);
        let Some(previous) = index.checked_sub(1).map(|i| &self.tokens[i].kind) else {
            return true;
        };
        *previous == TokenKind::LeftBrace
            || self.newlines && self.tokens[index].newline_before && previous.ends_expression()
    }

    /// `i++`
    fn increment_after(&mut self, left: Expr) -> Expr {
        let span = self.bump().to(self.bump());
        let symbol = self.slice(span);
        let edits = match is_place(&left) && self.starts_a_statement(left.span.start) {
            true => vec![Edit::new(span, format!(" {}= 1", &symbol[..1]))],
            false => Vec::new(),
        };
        self.report_habit(errors::increment(span, symbol, edits), symbol);
        let all = left.span.to(span);
        error(vec![left], all)
    }

    fn prefix(&mut self) -> Expr {
        let start = self.span();
        let op = match self.peek() {
            TokenKind::Minus => UnaryOp::Negate,
            TokenKind::Bang => UnaryOp::Not,
            TokenKind::Plus => return self.plus_sign(),
            TokenKind::Pipe | TokenKind::OrOr => return self.pipe_closure(),
            TokenKind::Lower if self.is_not() => return self.word_not(),
            // `2 ** 8`
            TokenKind::Star
                if self.touches(0)
                    && self.pos > 0
                    && self.tokens[self.pos - 1].kind == TokenKind::Star =>
            {
                let previous = self.tokens[self.pos - 1].span;
                let span = previous.to(self.bump());
                self.report_habit(errors::power(span), "**");
                let operand = self.nested(|span| error(Vec::new(), span), Self::prefix);
                let all = self.since(operand.span.start);
                return error(vec![operand], all);
            }
            _ => return self.postfix(),
        };
        self.bump();
        // The smallest Int has no positive counterpart, so it is one literal.
        if op == UnaryOp::Negate
            && *self.peek() == TokenKind::Int(1 << 63)
            && !(self.same_line(1)
                && matches!(
                    self.peek_at(1),
                    TokenKind::Dot
                        | TokenKind::LeftParen
                        | TokenKind::LeftBracket
                        | TokenKind::Question
                ))
        {
            self.bump();
            return Expr {
                kind: ExprKind::Int(i64::MIN),
                span: self.since(start.start),
            };
        }
        let operand = self.nested(|span| error(Vec::new(), span), Self::prefix);
        Expr {
            span: start.to(operand.span),
            kind: ExprKind::Unary {
                op,
                operand: Box::new(operand),
            },
        }
    }

    /// `+5` and `++i`
    fn plus_sign(&mut self) -> Expr {
        let first = self.span();
        if *self.peek_at(1) == TokenKind::Plus && self.touches(1) {
            let span = self.bump().to(self.bump());
            let operand = self.nested(|span| error(Vec::new(), span), Self::prefix);
            let edits = match is_place(&operand) && self.starts_a_statement(first.start) {
                true => vec![
                    Edit::new(span, ""),
                    Edit::new(Span::at(operand.span.end), " += 1"),
                ],
                false => Vec::new(),
            };
            self.report_habit(errors::increment(span, "++", edits), "++");
            let all = span.to(operand.span);
            return error(vec![operand], all);
        }
        if !self.peek_at(1).starts_expression() {
            self.unexpected("a value");
            return self.error_expr();
        }
        let why = "A number without a sign is positive.";
        self.report(errors::not_needed(first, "+", why));
        self.bump();
        self.nested(|span| error(Vec::new(), span), Self::prefix)
    }

    /// Whether the next word is `not` and means `!`. In `not(a)` it could be a
    /// function, but only if the program declares one.
    fn is_not(&self) -> bool {
        self.text() == "not"
            && !self.ordinary.contains(&"not")
            && self.same_line(1)
            && self.peek_at(1).starts_expression()
            && !matches!(self.peek_at(1), TokenKind::Minus | TokenKind::LeftBrace)
    }

    /// `not a`
    fn word_not(&mut self) -> Expr {
        let word = self.bump();
        // In Python, `not a == b` means `not (a == b)`.
        let operand = self.nested(|span| error(Vec::new(), span), |p| p.binary(COMPARE));
        let inside = Span::new(word.start, operand.span.start.max(word.end));
        let edits = match operand.kind {
            ExprKind::Binary { .. } => vec![
                Edit::new(inside, "!("),
                Edit::new(Span::at(operand.span.end), ")"),
            ],
            _ => vec![Edit::new(inside, "!")],
        };
        self.report_habit(errors::word_not(word, edits), "not");
        Expr {
            span: word.to(operand.span),
            kind: ExprKind::Unary {
                op: UnaryOp::Not,
                operand: Box::new(operand),
            },
        }
    }

    /// Reads a value and everything that can be attached to it: calls, indexes,
    /// fields and `?`.
    fn postfix(&mut self) -> Expr {
        let mut value = self.primary();
        let start = value.span.start;
        loop {
            // A line that starts with `(` or `[` is a new statement, but one
            // that starts with a `.` goes on.
            if self.at_line_start() && *self.peek() != TokenKind::Dot
                || self.stuck == Some(self.pos)
            {
                return value;
            }
            let kind = match self.peek() {
                TokenKind::LeftParen => {
                    let args = self.list(false, "a value", None, |p| {
                        // `add(a: 1, b: 2)`
                        if *p.peek() == TokenKind::Lower && *p.peek_at(1) == TokenKind::Colon {
                            p.needless_label("A call has only the values, in the right order.");
                        }
                        p.expr()
                    });
                    if let Some(closure) = self.foreign_function(&value, &args) {
                        return closure;
                    }
                    ExprKind::Call {
                        callee: Box::new(value),
                        args,
                    }
                }
                TokenKind::LeftBracket => {
                    let index = self.group(false, Self::expr);
                    ExprKind::Index {
                        base: Box::new(value),
                        index: Box::new(index),
                    }
                }
                TokenKind::Dot => {
                    self.bump();
                    let name = self.value_name("the name of a field or function");
                    ExprKind::Field {
                        base: Box::new(value),
                        name,
                    }
                }
                TokenKind::Question => match self.question(value) {
                    Ok(kind) => kind,
                    Err(broken) => return *broken,
                },
                _ => return value,
            };
            value = Expr {
                kind,
                span: self.since(start),
            };
            if self.grow() {
                value = error(Vec::new(), value.span);
            }
        }
    }

    /// `function(x) { ... }`, which looks like a call at first.
    fn foreign_function(&mut self, callee: &Expr, args: &[Expr]) -> Option<Expr> {
        let ExprKind::Name(name) = &callee.kind else {
            return None;
        };
        if !FUNCTION_WORDS.contains(&name.as_str())
            || *self.peek() != TokenKind::LeftBrace
            || self.before_block
            || self.at_line_start()
        {
            return None;
        }
        let title = "closures start with `fn`";
        self.report_habit(errors::foreign_word(callee.span, name, title, "fn"), name);
        let params: Option<Vec<_>> = args.iter().map(closure_param).collect();
        for (name, _) in params.iter().flatten() {
            self.declare(&name.text);
        }
        let body = self.block();
        let span = self.since(callee.span.start);
        Some(match params {
            Some(params) => closure(params, body, span),
            None => error(Vec::new(), span),
        })
    }

    /// Reads a `?` after a value. An error is for `a ? b : c`.
    fn question(&mut self, value: Expr) -> Result<ExprKind, Box<Expr>> {
        let start = value.span.start;
        let question = self.bump();
        let starts_value = |p: &Self, distance: usize| {
            let word = match p.pos + distance < p.tokens.len() {
                true => p.slice(p.tokens[p.pos + distance].span),
                false => "",
            };
            p.same_line(distance)
                && p.peek_at(distance).starts_expression()
                && !matches!(
                    p.peek_at(distance),
                    TokenKind::LeftParen
                        | TokenKind::LeftBracket
                        | TokenKind::LeftBrace
                        | TokenKind::Minus
                )
                && !matches!(word, "and" | "or" | "then" | "do")
        };
        if *self.peek() == TokenKind::Question && self.touches(0) && starts_value(self, 1) {
            let span = question.to(self.bump());
            self.report_habit(errors::default_operator(span), "??");
            let other = self.nested(|span| error(Vec::new(), span), Self::prefix);
            return Err(Box::new(error(vec![value, other], self.since(start))));
        }
        if !starts_value(self, 0) {
            return Ok(ExprKind::Try(Box::new(value)));
        }
        self.report_habit(errors::ternary(question), "");
        let mut parts = vec![value, self.expr()];
        if self.eat(&TokenKind::Colon).is_some() {
            parts.push(self.expr());
        }
        let span = self.since(start);
        self.ternary = Some(span);
        Err(Box::new(error(parts, span)))
    }

    // Values.

    fn primary(&mut self) -> Expr {
        let token = self.span();
        let start = token.start;
        // `mtach x { ... }`
        if self.misspelled_keyword(&["if", "match", "return"]) {
            return self.compound(start);
        }
        if let Some(call) = self.new_call() {
            return call;
        }
        if self.needless_prefix() {
            return self.primary();
        }
        let kind = match self.peek() {
            &TokenKind::Int(value) => {
                let text = self.text();
                match i64::try_from(value) {
                    Ok(value) => ExprKind::Int(value),
                    Err(_) => {
                        self.report(crate::lexer::int_too_big(token, text));
                        ExprKind::Error(Vec::new())
                    }
                }
            }
            &TokenKind::Float(value) => ExprKind::Float(value),
            TokenKind::BadNumber => ExprKind::Error(Vec::new()),
            TokenKind::True => ExprKind::Bool(true),
            TokenKind::False => ExprKind::Bool(false),
            TokenKind::Break => ExprKind::Break,
            TokenKind::Continue => ExprKind::Continue,
            TokenKind::Lower => self.name(),
            TokenKind::Unknown if !self.at_line_start() || self.same_line(1) => {
                self.bump();
                // `@name` is most likely meant to be `name`.
                if self.peek().starts_expression() && self.same_line(0) {
                    return self.nested(|span| error(Vec::new(), span), Self::postfix);
                }
                return error(Vec::new(), token);
            }
            _ => return self.compound(start),
        };
        self.bump();
        Expr { kind, span: token }
    }

    fn name(&mut self) -> ExprKind {
        let (text, span) = (self.text(), self.span());
        let is_null = matches!(text, "null" | "nil" | "undefined");
        if is_null && !self.ordinary.contains(&text) {
            self.report_habit(errors::null(span, text), text);
            return ExprKind::Error(Vec::new());
        }
        ExprKind::Name(text.to_string())
    }

    /// Handles `new Point(1, 2)`. Whether `Point` is a struct or a variant is
    /// not known here, so the message says what to write for each, and the
    /// call itself is not looked at again. Its values still are.
    fn new_call(&mut self) -> Option<Expr> {
        let is_new = *self.peek() == TokenKind::Lower
            && self.text() == "new"
            && self.same_line(2)
            && *self.peek_at(1) == TokenKind::Upper
            && *self.peek_at(2) == TokenKind::LeftParen
            && !self.ordinary.contains(&"new");
        if !is_new {
            return None;
        }
        let start = self.span();
        let name = self.slice(self.tokens[self.pos + 1].span);
        self.report_habit(errors::new_call(start, name), "new");
        self.bump();
        self.bump();
        let args = self.list(false, "a value", None, Self::expr);
        Some(error(args, self.since(start.start)))
    }

    /// Handles `new Point { x: 1 }` and `f"hello {name}"`: a word in front of
    /// a value that other languages need there. Returns whether there was one.
    fn needless_prefix(&mut self) -> bool {
        if *self.peek() != TokenKind::Lower || !self.same_line(1) {
            return false;
        }
        match (self.text(), self.peek_at(1)) {
            ("new", TokenKind::Upper) => {
                self.needless_word(
                    "A struct is built from its name and its fields, as in \
                     `Point { x: 1, y: 2 }`. A variant is written like a call: `Circle(1.0)`.",
                );
                true
            }
            // No space between the letter and the quote.
            ("f", TokenKind::StringStart) if self.touches(1) => {
                self.report_habit(errors::string_prefix(self.span(), "f"), "f\"");
                self.bump();
                true
            }
            _ => false,
        }
    }

    /// Reads a value that is made of other things.
    fn compound(&mut self, start: usize) -> Expr {
        let kind = match self.peek() {
            TokenKind::StringStart => self.string(),
            TokenKind::Upper => self.variant_or_struct(),
            TokenKind::LeftParen => self.parentheses(),
            TokenKind::LeftBracket => self.array_or_map(),
            // In `if { }` the condition is missing, and this is the body. But
            // in `if { a } { b }` it is the condition.
            TokenKind::LeftBrace
                if !self.before_block
                    || self.tokens[self.partners[self.pos] + 1].kind == TokenKind::LeftBrace =>
            {
                ExprKind::Block(self.block())
            }
            TokenKind::If => self.if_expression(),
            TokenKind::Match => self.match_expression(),
            TokenKind::Fn => self.closure(),
            TokenKind::Return => {
                self.bump();
                // Other than after an operator, the line may end here.
                let has_value = self.peek().starts_expression()
                    && !self.tokens[self.pos].newline_before
                    && !(self.before_block && *self.peek() == TokenKind::LeftBrace);
                let value = has_value.then(|| Box::new(self.expr()));
                ExprKind::Return(value)
            }
            TokenKind::Let | TokenKind::Var | TokenKind::While | TokenKind::For
                if self.same_line(0) =>
            {
                return self.statement_as_value();
            }
            _ => return self.missing_value(),
        };
        Expr {
            kind,
            span: self.since(start),
        }
    }

    /// Reports that there is no value where one is needed.
    fn missing_value(&mut self) -> Expr {
        let after_statement = self.tokens[self.pos].newline_before
            && (self.pos.checked_sub(1)).is_none_or(|previous| {
                let kind = &self.tokens[previous].kind;
                kind.ends_expression() || *kind == TokenKind::LeftBrace
            });
        if *self.peek() == TokenKind::Else {
            self.give_up(errors::lonely_else(self.span()));
        } else if after_statement && !self.peek().is_closer() {
            let error = errors::unexpected(&self.describe(), "a statement", self.span());
            self.give_up(error);
        } else if *self.peek() == TokenKind::LeftBrace {
            // The block after a condition that isn't there.
            let previous = &self.tokens[self.pos.saturating_sub(1)];
            let after = Some(self.slice(previous.span));
            self.give_up(errors::missing("a value", after, previous.span.end));
        } else {
            self.unexpected("a value");
        }
        self.error_expr()
    }

    /// `let x = while a { }`
    fn statement_as_value(&mut self) -> Expr {
        let (keyword, text) = (self.span(), self.text());
        let errors = self.found.len();
        let statement = self.statement();
        let inner = self.found.split_off(errors);
        self.report(errors::statement_as_value(keyword, text, statement.span));
        self.found.extend(inner);
        let span = statement.span;
        Expr {
            kind: ExprKind::Block(Block {
                statements: vec![statement],
                value: None,
                span,
            }),
            span,
        }
    }

    pub(super) fn string(&mut self) -> ExprKind {
        let mut parts: Vec<StringPart> = Vec::new();
        self.bump();
        loop {
            match self.peek() {
                TokenKind::Text(text) => {
                    // The lexer makes several pieces if it repaired something.
                    match parts.last_mut() {
                        Some(StringPart::Text(last)) => last.push_str(text),
                        _ => parts.push(StringPart::Text(text.clone())),
                    }
                    self.pos += 1;
                }
                TokenKind::InterpolationStart => {
                    let start = self.span().start;
                    let value = self.group(false, Self::interpolation);
                    if value.is_none() {
                        self.report(errors::empty_interpolation(self.since(start)));
                    }
                    parts.extend(value.map(StringPart::Code));
                }
                _ => break,
            }
        }
        self.eat(&TokenKind::StringEnd);
        ExprKind::String(parts)
    }

    /// Reads the code between `{` and `}` in a string.
    fn interpolation(&mut self) -> Option<Expr> {
        if self.peek().is_closer() {
            return None;
        }
        let value = self.expr();
        if *self.peek() == TokenKind::Colon {
            let start = self.span();
            let error = errors::format_in_interpolation(start);
            while !self.peek().is_closer() {
                self.skip_one();
            }
            self.report_instead(error, Some("format".to_string()), self.since(start.start));
        } else if self.tokens[self.pos].newline_before {
            // Only a semicolon does that, and it is reported.
            self.stuck = Some(self.pos);
        }
        Some(value)
    }

    /// Reads `None`, `Json.Null` or `Point { x: 1.0 }`.
    fn variant_or_struct(&mut self) -> ExprKind {
        let first = self.type_name("a variant");
        if *self.peek() == TokenKind::LeftBrace && self.is_struct_literal() {
            return self.struct_literal(first);
        }
        if *self.peek() == TokenKind::Dot && *self.peek_at(1) == TokenKind::Upper {
            self.bump();
            let name = self.type_name("a variant");
            return ExprKind::Variant {
                enum_name: Some(first),
                name,
            };
        }
        ExprKind::Variant {
            enum_name: None,
            name: first,
        }
    }

    /// Whether the `{` after a capitalised name starts a struct literal.
    /// `{ name:` is never the start of a block, so two tokens decide it. The
    /// other cases are mistakes, and only serve to explain them.
    fn is_struct_literal(&self) -> bool {
        let is_name = matches!(self.peek_at(1), TokenKind::Lower | TokenKind::Upper);
        match self.peek_at(2) {
            TokenKind::Colon if is_name => return true,
            TokenKind::Comma if is_name => return true,
            _ if self.before_block || self.at_line_start() => return false,
            TokenKind::Equal | TokenKind::RightBrace if is_name => return true,
            _ => {}
        }
        matches!(
            self.peek_at(1),
            TokenKind::RightBrace | TokenKind::DotDot | TokenKind::StringStart
        )
    }

    fn struct_literal(&mut self, name: Name) -> ExprKind {
        let start = self.span().start;
        let is_empty = self.peek_at(1).is_closer();
        let fields = self.list(true, "a field", Some("values"), |p| {
            // `..base`
            if *p.peek() == TokenKind::DotDot {
                p.report(errors::spread(p.span()));
                p.bump();
                if p.peek().starts_expression() {
                    p.expr();
                }
                return None;
            }
            let field = p.value_name("the name of a field");
            let is_short =
                !field.is_missing() && (p.peek().is_closer() || *p.peek() == TokenKind::Comma);
            if is_short {
                p.report(errors::short_field(field.span, &field.text));
                let value = Expr {
                    kind: ExprKind::Name(field.text.clone()),
                    span: field.span,
                };
                return Some((field, value));
            }
            let instead = [TokenKind::Equal, TokenKind::FatArrow];
            let value = match p.expect(&TokenKind::Colon, ":", "a `:` with a value", &instead) {
                true => p.expr(),
                false => p.error_expr(),
            };
            Some((field, value))
        });
        if is_empty {
            self.report(errors::empty_literal(self.since(start), &name.text));
        }
        ExprKind::Struct {
            name,
            fields: fields.into_iter().flatten().collect(),
        }
    }

    fn parentheses(&mut self) -> ExprKind {
        let start = self.span().start;
        if *self.peek_at(1) == TokenKind::RightParen {
            self.group(false, |_| {});
            return ExprKind::Unit;
        }
        let has_comma = std::cell::Cell::new(false);
        let mut values = self.group(false, |p| {
            let mut values = vec![p.expr()];
            while *p.peek() == TokenKind::Comma {
                has_comma.set(true);
                p.bump();
                if !p.peek().is_closer() {
                    values.push(p.expr());
                }
            }
            values
        });
        if !has_comma.get()
            && let Some(value) = values.pop()
        {
            return ExprKind::Paren(Box::new(value));
        }
        // `(a, b) => a + b` is another mistake, which is reported later.
        if *self.peek() != TokenKind::FatArrow || self.in_guard {
            self.report(errors::tuple(self.since(start)));
        }
        ExprKind::Error(values)
    }

    fn array_or_map(&mut self) -> ExprKind {
        // `[:]`
        if *self.peek_at(1) == TokenKind::Colon && *self.peek_at(2) == TokenKind::RightBracket {
            self.group(false, |p| p.bump());
            return ExprKind::Map(Vec::new());
        }
        // The first entry decides which of the two it is.
        let mut is_map = None;
        let entries = self.list(false, "a value", None, |p| {
            let key = p.expr();
            let has_value = *p.peek() == TokenKind::Colon;
            if *is_map.get_or_insert(has_value) {
                let value = match p.expect(&TokenKind::Colon, ":", "a `:` with a value", &[]) {
                    true => p.expr(),
                    false => p.error_expr(),
                };
                return (key, Some(value));
            }
            (key, None)
        });
        match is_map {
            Some(true) => ExprKind::Map(
                (entries.into_iter())
                    .filter_map(|(key, value)| Some((key, value?)))
                    .collect(),
            ),
            _ => ExprKind::Array(entries.into_iter().map(|(value, _)| value).collect()),
        }
    }

    // Expressions that start with a keyword.

    fn if_expression(&mut self) -> ExprKind {
        // A long chain of `else if` is read in a loop and put together from the
        // end, so that it doesn't need a deep call stack.
        let mut branches = Vec::new();
        let mut last = None;
        loop {
            let start = self.bump().start;
            let condition = self.condition();
            let body = self.body("an `if`");
            branches.push((start, condition, body));
            if self.grow() {
                return ExprKind::Error(Vec::new());
            }
            // `} esle {`
            if !self.at_line_start() {
                self.misspelled_keyword(&["else"]);
            }
            match self.peek() {
                TokenKind::Else if *self.peek_at(1) == TokenKind::If => {
                    self.bump();
                }
                TokenKind::Else => {
                    self.bump();
                    last = Some(self.body("an `else`"));
                    break;
                }
                // `elif a { }`
                TokenKind::Lower
                    if matches!(self.text(), "elif" | "elsif" | "elseif")
                        && self.same_line(1)
                        && self.peek_at(1).starts_expression()
                        // This could be a call on a line of its own.
                        && !(self.at_line_start()
                            && matches!(
                                self.peek_at(1),
                                TokenKind::LeftParen | TokenKind::LeftBracket | TokenKind::Minus
                            )) =>
                {
                    let word = self.text();
                    let title = format!("Nawia doesn't use `{word}`");
                    let error = errors::foreign_word(self.span(), word, &title, "else if");
                    self.report_habit(error, word);
                }
                _ => break,
            }
        }

        let end = self.previous_end();
        let mut otherwise = last.map(|block| {
            Box::new(Expr {
                span: block.span,
                kind: ExprKind::Block(block),
            })
        });
        let mut whole = ExprKind::Error(Vec::new());
        while let Some((start, condition, then)) = branches.pop() {
            whole = ExprKind::If {
                condition: Box::new(condition),
                then,
                otherwise: otherwise.take(),
            };
            if branches.is_empty() {
                break;
            }
            otherwise = Some(Box::new(Expr {
                kind: std::mem::replace(&mut whole, ExprKind::Break),
                span: Span::new(start, end.max(start)),
            }));
        }
        whole
    }

    fn match_expression(&mut self) -> ExprKind {
        self.bump();
        let subject = Box::new(self.condition());
        if *self.peek() != TokenKind::LeftBrace {
            self.unexpected("a list of cases in braces");
            if !self.skip_to_brace() {
                return ExprKind::Match {
                    subject,
                    arms: Vec::new(),
                };
            }
        }
        let arms = self.group(true, |p| {
            let mut arms = Vec::new();
            while !p.peek().is_closer() {
                let before = p.pos;
                arms.push(p.arm());
                if p.eat(&TokenKind::Comma).is_some()
                    || p.peek().is_closer()
                    || p.at_line_start() && p.pos > before
                {
                    continue;
                }
                if p.stuck != Some(p.pos) && p.starts_pattern() && p.pos > before {
                    p.report(errors::missing_comma(p.previous_end()));
                    continue;
                }
                p.unexpected("`,` or a new line");
                if p.pos == before {
                    p.skip_one();
                }
                p.skip_to_comma();
            }
            arms
        });
        ExprKind::Match { subject, arms }
    }

    fn arm(&mut self) -> Arm {
        let start = self.span().start;
        // `case 1 => ...`
        if self.text() == "case" && self.same_line(1) {
            let is_word = !matches!(
                self.peek_at(1),
                TokenKind::FatArrow
                    | TokenKind::If
                    | TokenKind::Pipe
                    | TokenKind::Arrow
                    | TokenKind::Colon
            );
            if is_word {
                self.needless_word("Each case is only a pattern, `=>` and a value.");
            }
        }
        let pattern = self.pattern();
        let guard = self.eat(&TokenKind::If).map(|_| {
            let outer = std::mem::replace(&mut self.in_guard, true);
            let guard = self.expr();
            self.in_guard = outer;
            guard
        });
        let body = match self.arm_arrow(guard.is_some()) {
            true => self.arm_body(),
            false => self.error_expr(),
        };
        Arm {
            span: pattern.span.to(self.since(start)),
            pattern,
            guard,
            body,
        }
    }

    /// Reads the `=>` of an arm. Returns whether a value comes next.
    fn arm_arrow(&mut self, has_guard: bool) -> bool {
        // The first one is a pattern that should be a condition: `n > 5 =>`.
        let is_comparison = matches!(binary_operator(self.peek()), Some((_, COMPARE)));
        if is_comparison && !has_guard && !self.at_line_start() {
            let wanted = "`=>`";
            let error = errors::unexpected(&self.describe(), wanted, self.span())
                .with_help("a condition comes after the pattern and an `if`: `n if n > 5 => ...`");
            self.give_up(error);
        } else if *self.peek() == TokenKind::Comma {
            let error = errors::unexpected("`,`", "`=>`", self.span())
                .with_help("for one case with several patterns, write `A | B => ...`");
            self.give_up(error);
        } else if binary_operator(self.peek()).is_some() && !has_guard && !self.at_line_start() {
            // `n + 1 =>`
            let error = errors::unexpected(&self.describe(), "`=>`", self.span()).with_help(
                "a pattern can't calculate. Give the value a name, and test it after an `if`: \
                 `n if n + 1 == 5 => ...`",
            );
            self.give_up(error);
        } else {
            let instead = [TokenKind::Arrow, TokenKind::Colon, TokenKind::Equal];
            return self.expect(&TokenKind::FatArrow, "=>", "`=>`", &instead);
        }
        // Skip to the `=>`, because the value after it may have mistakes too.
        while !self.peek().is_closer() && !self.at_line_start() {
            if self.eat(&TokenKind::FatArrow).is_some() {
                return true;
            }
            self.skip_one();
        }
        false
    }

    fn arm_body(&mut self) -> Expr {
        let value = self.statement_expression();
        let operator = self.span();
        if assign_operator(self.peek()).is_none() || self.at_line_start() {
            return value;
        }
        // `Some(x) => total += x`
        let text = self.text();
        let errors = self.found.len();
        let statement = self.assignment(value);
        let inner = self.found.split_off(errors);
        self.report_habit(errors::assign_in_arm(operator, text, statement.span), text);
        self.found.extend(inner);
        let span = statement.span;
        Expr {
            kind: ExprKind::Block(Block {
                statements: vec![statement],
                value: None,
                span,
            }),
            span,
        }
    }

    /// Reads `fn(x) { ... }`.
    fn closure(&mut self) -> ExprKind {
        self.bump();
        // `let add = fn add(a) { ... }`
        if matches!(self.peek(), TokenKind::Lower | TokenKind::Upper)
            && *self.peek_at(1) == TokenKind::LeftParen
        {
            let why = "A closure has no name of its own. The variable that holds it has one.";
            self.report(errors::not_needed(self.span(), self.text(), why));
            self.bump();
        }
        let params = match self.peek() {
            TokenKind::LeftParen => self.list(false, "a parameter", None, |p| {
                let name = p.value_name("a parameter");
                p.declare(&name.text);
                let ty = p.eat(&TokenKind::Colon).map(|_| p.ty());
                (name, ty)
            }),
            // `fn x { x + 1 }`
            TokenKind::Lower if *self.peek_at(1) == TokenKind::LeftBrace => {
                let gap = Span::new(self.previous_end(), self.span().end);
                self.report(errors::bare_parameter(self.span(), self.text(), gap));
                let name = self.value_name("a parameter");
                self.declare(&name.text);
                vec![(name, None)]
            }
            _ => {
                self.missing_parameters();
                Vec::new()
            }
        };
        let result = self.result_type();
        let body = self.body("a closure");
        ExprKind::Closure {
            params,
            result,
            body,
        }
    }
}

fn join(left: Expr, op: BinaryOp, op_span: Span, right: Expr) -> Expr {
    Expr {
        span: left.span.to(right.span),
        kind: ExprKind::Binary {
            op,
            op_span,
            left: Box::new(left),
            right: Box::new(right),
        },
    }
}

fn closure(params: Vec<(Name, Option<Type>)>, body: Block, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Closure {
            params,
            result: None,
            body,
        },
        span,
    }
}

/// The edits that turn `head body` into `fn(params) { body }`.
fn closure_edits(head: Span, params: &str, body: &Block, has_braces: bool) -> Vec<Edit> {
    let mut edits = vec![Edit::new(head, format!("fn({params})"))];
    if !has_braces {
        edits.extend(errors::braces_around(body.span));
    }
    edits
}

/// The parameters that are meant by `x`, `(x)`, `(x, y)` or `()`.
fn closure_params(expr: &Expr) -> Option<Vec<(Name, Option<Type>)>> {
    match &expr.kind {
        ExprKind::Unit => Some(Vec::new()),
        ExprKind::Paren(inner) => closure_param(inner).map(|param| vec![param]),
        ExprKind::Error(parts) if !parts.is_empty() => parts.iter().map(closure_param).collect(),
        _ => closure_param(expr).map(|param| vec![param]),
    }
}

fn closure_param(expr: &Expr) -> Option<(Name, Option<Type>)> {
    match &expr.kind {
        ExprKind::Name(text) => {
            let name = Name {
                text: text.clone(),
                span: expr.span,
            };
            Some((name, None))
        }
        _ => None,
    }
}

/// Whether an expression can get a new value.
fn is_place(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Name(_) => true,
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => is_place(base),
        _ => false,
    }
}
