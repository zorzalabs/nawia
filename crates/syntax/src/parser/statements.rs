//! Blocks and statements.

use nawia_diagnostics::{Edit, Span};

use super::items::block_of;
use super::{Parser, brackets, errors};
use crate::TokenKind;
use crate::ast::*;

/// The operators that change a variable. `None` is a plain `=`.
pub(super) fn assign_operator(kind: &TokenKind) -> Option<Option<BinaryOp>> {
    Some(match kind {
        TokenKind::Equal => None,
        TokenKind::PlusEqual => Some(BinaryOp::Add),
        TokenKind::MinusEqual => Some(BinaryOp::Subtract),
        TokenKind::StarEqual => Some(BinaryOp::Multiply),
        TokenKind::SlashEqual => Some(BinaryOp::Divide),
        TokenKind::PercentEqual => Some(BinaryOp::Remainder),
        _ => return None,
    })
}

impl Parser<'_> {
    /// Reads `{ ... }`.
    pub(super) fn block(&mut self) -> Block {
        let start = self.span().start;
        let statements = self.group(true, |p| {
            let mut statements = Vec::new();
            while !p.peek().is_closer() {
                let before = p.pos;
                let statement = p.statement();
                p.end_of_statement(Some(&statement));
                statements.push(statement);
                if p.pos == before {
                    p.skip_one();
                    p.skip_line();
                }
            }
            statements
        });
        block_of(statements, self.since(start))
    }

    pub(super) fn statement(&mut self) -> Stmt {
        let error = |span| Stmt {
            kind: StmtKind::Error,
            span,
        };
        self.nested(error, |p| {
            let start = p.span().start;
            p.foreign_words();
            // It can be that only an `import` was there.
            if p.peek().is_closer() && p.previous_end() > start {
                return error(p.since(start));
            }
            // `_ = f()`
            if *p.peek() == TokenKind::Underscore && *p.peek_at(1) == TokenKind::Equal {
                p.report_habit(errors::underscore_target(p.span()), "");
                let start = p.span();
                p.bump();
                return p.let_value(start.start, false, Binding::Ignore(start));
            }
            if brackets::starts_declaration(&p.tokens, p.pos) {
                let start = p.span().start;
                p.misplaced_item("a function");
                return error(p.since(start));
            }
            if let Some(body) = p.try_and_catch() {
                return body;
            }
            match p.peek() {
                TokenKind::Let | TokenKind::Var => p.let_statement("the name of a variable"),
                TokenKind::While => p.while_statement(),
                TokenKind::For => p.for_statement(),
                _ => {
                    let start = p.statement_expression();
                    p.assignment(start)
                }
            }
        })
    }

    /// Handles `try { ... } catch (e) { ... }`. The code in the `try` is read
    /// as a block, so that mistakes in it still show up. The rest is skipped,
    /// because it is about an error that nothing throws.
    fn try_and_catch(&mut self) -> Option<Stmt> {
        let is_try = *self.peek() == TokenKind::Lower
            && self.text() == "try"
            && self.same_line(1)
            && *self.peek_at(1) == TokenKind::LeftBrace
            && !self.ordinary.contains(&"try");
        if !is_try {
            return None;
        }
        let start = self.span();
        self.report_habit(errors::try_catch(start), "try");
        self.bump();
        let body = self.block();
        let span = self.since(start.start);
        let is_part = |p: &Self| {
            *p.peek() == TokenKind::Lower
                && matches!(p.text(), "catch" | "except" | "finally" | "rescue")
        };
        while is_part(self) {
            let part = self.span().start;
            self.bump();
            // `catch (e)`, `catch e`, `except Error as e:`
            while !self.peek().is_closer()
                && *self.peek() != TokenKind::LeftBrace
                && !self.at_line_start()
            {
                self.skip_one();
            }
            if *self.peek() == TokenKind::LeftBrace && !self.at_line_start() {
                self.skip_one();
            }
            self.muted.push(self.since(part));
        }
        Some(Stmt {
            kind: StmtKind::Expr(Expr {
                kind: ExprKind::Block(body),
                span,
            }),
            span,
        })
    }

    /// Checks that the statement ends here, and skips what doesn't belong.
    pub(super) fn end_of_statement(&mut self, statement: Option<&Stmt>) {
        if self.peek().is_closer() || self.at_line_start() {
            return;
        }
        if self.stuck == Some(self.pos) {
            return self.skip_line();
        }
        let starts_statement = self.peek().starts_expression()
            || matches!(
                self.peek(),
                TokenKind::Let
                    | TokenKind::Var
                    | TokenKind::While
                    | TokenKind::For
                    | TokenKind::Struct
                    | TokenKind::Enum
            );
        if !starts_statement {
            self.junk_after_statement(statement);
            return self.skip_line();
        }

        // Once per line is enough. Three words in a row are no three mistakes.
        let last = self.split_at.replace(self.pos);
        if last.is_some_and(|last| {
            let between = self.tokens.get(last + 1..=self.pos);
            between.is_some_and(|tokens| tokens.iter().all(|token| !token.newline_before))
        }) {
            return;
        }

        let second = self.span();
        let gap = Span::new(self.previous_end(), second.start.max(self.previous_end()));
        // `print "hello"`
        if let Some(StmtKind::Expr(Expr {
            kind: ExprKind::Name(name),
            ..
        })) = statement.map(|s| &s.kind)
            && matches!(
                self.peek(),
                TokenKind::StringStart | TokenKind::Lower | TokenKind::Upper | TokenKind::Int(_)
            )
        {
            let errors = self.found.len();
            let argument = self.expr();
            let is_complete = self.peek().is_closer() || self.at_line_start();
            if is_complete && self.found.len() == errors {
                let error = errors::call_without_parentheses(name, gap, argument.span);
                self.report_habit(error, name);
                return;
            }
            let inner = self.found.split_off(errors);
            self.report_two_statements(second, gap);
            self.found.extend(inner);
            return self.end_of_statement(None);
        }
        self.report_two_statements(second, gap);
    }

    fn report_two_statements(&mut self, second: Span, gap: Span) {
        let indent = errors::indentation(self.source, gap.start);
        // The parser moved on, but the error is about the place before.
        self.report(errors::two_statements(second, gap, indent));
    }

    /// Reports something after a statement that can't start a new one.
    fn junk_after_statement(&mut self, statement: Option<&Stmt>) {
        let value = match statement.map(|s| &s.kind) {
            Some(StmtKind::Expr(value)) => Some(value),
            _ => None,
        };
        let is_colon = *self.peek() == TokenKind::Colon;
        let error = errors::after_the_end(&self.describe(), self.span());
        self.give_up(match value.map(|v| &v.kind) {
            // `x: Int = 5`
            Some(ExprKind::Name(name)) if is_colon => error.with_fix(
                "to make a variable, start with `let` or `var`",
                vec![Edit::new(
                    Span::at(value.map_or(0, |v| v.span.start)),
                    match name.is_empty() {
                        true => "",
                        false => "let ",
                    },
                )],
            ),
            // `{"a": 1}`
            Some(ExprKind::String(_)) if is_colon => {
                error.with_help("a map is written with square brackets: `[\"a\": 1]`")
            }
            _ => error,
        });
    }

    pub(super) fn let_statement(&mut self, what: &str) -> Stmt {
        let keyword = self.span();
        let mut mutable = *self.peek() == TokenKind::Var;
        self.bump();
        // `let mut x = 5`
        if self.text() == "mut" && self.same_line(0) && *self.peek_at(1) == TokenKind::Lower {
            let span = keyword.to(self.span());
            let title = "a variable that can change starts with `var`";
            self.report_habit(errors::foreign_word(span, "mut", title, "var"), "mut");
            self.bump();
            mutable = true;
        }
        let name = match self.peek() {
            TokenKind::Underscore => Binding::Ignore(self.bump()),
            _ => {
                let name = self.value_name(what);
                self.declare(&name.text);
                Binding::Name(name)
            }
        };
        self.let_value(keyword.start, mutable, name)
    }

    /// Reads the part of a `let` after the name.
    fn let_value(&mut self, start: usize, mutable: bool, name: Binding) -> Stmt {
        let ty = self.eat(&TokenKind::Colon).map(|_| self.ty());
        let has_value = self.expect(
            &TokenKind::Equal,
            "=",
            "a `=` with a value",
            &[TokenKind::EqualEqual],
        );
        let value = match has_value {
            true => self.expr(),
            false => self.error_expr(),
        };
        Stmt {
            kind: StmtKind::Let {
                mutable,
                name,
                ty,
                value,
            },
            span: self.since(start),
        }
    }

    /// Reads the rest of an assignment, if `target` is the start of one.
    pub(super) fn assignment(&mut self, target: Expr) -> Stmt {
        let start = target.span;
        let op = match assign_operator(self.peek()) {
            Some(op) if !self.at_line_start() => op,
            _ => {
                return Stmt {
                    span: target.span,
                    kind: StmtKind::Expr(target),
                };
            }
        };
        let target = self.check_target(target);
        self.bump();
        let value = self.expr();
        Stmt {
            span: start.to(value.span),
            kind: StmtKind::Assign { target, op, value },
        }
    }

    /// Only a variable can change, or something in one.
    fn check_target(&mut self, target: Expr) -> Expr {
        let mut place = &target;
        while let ExprKind::Field { base, .. } | ExprKind::Index { base, .. } = &place.kind {
            place = base;
        }
        let what = match &place.kind {
            ExprKind::Name(_) | ExprKind::Error(_) => return target,
            ExprKind::Call { .. } => "the result of a call",
            ExprKind::Paren(_) => "something in parentheses",
            ExprKind::Variant { .. } => "a variant",
            ExprKind::Binary { .. } | ExprKind::Unary { .. } => "the result of a calculation",
            ExprKind::Int(_) | ExprKind::Float(_) => "a number",
            ExprKind::String(_) => "a string",
            _ => "this value",
        };
        let span = target.span;
        self.report(errors::bad_target(place.span, what));
        Expr {
            kind: ExprKind::Error(vec![target]),
            span,
        }
    }

    fn while_statement(&mut self) -> Stmt {
        let start = self.bump().start;
        let condition = self.condition();
        let body = self.body("a `while`");
        Stmt {
            kind: StmtKind::While { condition, body },
            span: self.since(start),
        }
    }

    fn for_statement(&mut self) -> Stmt {
        let start = self.bump().start;
        let is_name = |kind: &TokenKind| matches!(kind, TokenKind::Lower | TokenKind::Underscore);
        let (names, iterable) = if *self.peek() != TokenKind::LeftParen
            || is_name(self.peek_at(1)) && *self.peek_at(2) == TokenKind::Comma
        {
            self.for_head()
        } else if is_name(self.peek_at(1)) && *self.peek_at(2) == TokenKind::In {
            // `for (x in names) { ... }`
            let open = self.span();
            let head = self.group(false, Self::for_head);
            let close = Span::new(self.previous_end() - 1, self.previous_end());
            self.report_habit(errors::for_in_parentheses(open, close), "parentheses");
            head
        } else {
            // `for (i = 0; i < 10; i++) { ... }`
            let start = self.span().start;
            self.skip_one();
            let head = self.since(start);
            let error = errors::counting_for(head);
            self.report_instead(error, Some("counting".to_string()), head);
            let names = ForNames::One(Binding::Ignore(head));
            (names, Iterable::Value(self.error_expr()))
        };
        let body = self.body("a `for`");
        Stmt {
            kind: StmtKind::For {
                names,
                iterable,
                body,
            },
            span: self.since(start),
        }
    }

    /// Reads `name in value` or `(key, value) in map.entries()`.
    fn for_head(&mut self) -> (ForNames, Iterable) {
        let names = self.for_names();
        // `for x of names`
        if *self.peek() == TokenKind::Lower && self.text() == "of" {
            self.report(errors::wrong_symbol(self.span(), "of", "in"));
            self.bump();
        } else if *self.peek() == TokenKind::Lower
            && self.same_line(1)
            && self.peek_at(1).starts_expression()
            && match self.peek_at(1) {
                // `for x names {`
                TokenKind::LeftBrace => false,
                // `for x names[0] {` and `for x on [1, 2] {`
                TokenKind::LeftParen | TokenKind::LeftBracket | TokenKind::Minus => {
                    self.text().len() <= 3 && !self.touches(1)
                }
                _ => true,
            }
        {
            // `for x on names`: a word in front of a value can only be a wrong
            // `in` here.
            let (word, span) = (self.text(), self.span());
            self.report(errors::misspelled_keyword(span, word, "in"));
            self.bump();
        } else if self.peek().starts_expression()
            && !self.at_line_start()
            && *self.peek() != TokenKind::LeftBrace
        {
            // `for x names {`
            let at = Span::at(self.span().start);
            let error = errors::missing("`in`", None, self.previous_end());
            self.report(error.with_fix("add it", vec![Edit::new(at, "in ")]));
        } else {
            let instead = [TokenKind::Colon, TokenKind::Equal];
            self.expect(&TokenKind::In, "in", "`in`", &instead);
        }
        let iterable = match self.stuck == Some(self.pos) {
            true => Iterable::Value(self.error_expr()),
            false => self.iterable(),
        };
        (names, iterable)
    }

    fn for_names(&mut self) -> ForNames {
        let start = self.span().start;
        if *self.peek() != TokenKind::LeftParen {
            let first = self.for_name();
            if *self.peek() != TokenKind::Comma {
                return ForNames::One(first);
            }
            // `for k, v in`
            self.bump();
            let second = self.for_name();
            let span = self.since(start);
            let error = errors::foreign_for(span, "two names need parentheses")
                .with_explanation(
                    "With two names, a `for` loop walks through the entries of a map, as in \
                     `for (name, age) in ages.entries()`.",
                )
                .with_fix(
                    "add them",
                    vec![
                        Edit::new(Span::at(span.start), "("),
                        Edit::new(Span::at(span.end), ")"),
                    ],
                );
            self.report(error);
            return ForNames::Entry(first, second);
        }
        let mut names = self.list(false, "a name", None, Self::for_name).into_iter();
        match (names.next(), names.next(), names.next()) {
            (Some(first), Some(second), None) => ForNames::Entry(first, second),
            (first, ..) => {
                let span = self.since(start);
                let error = errors::foreign_for(span, "there have to be exactly two names");
                self.report(error.with_help(
                    "for the entries of a map, write `for (key, value) in map.entries()`. For \
                     anything else, write one name without parentheses",
                ));
                ForNames::One(first.unwrap_or(Binding::Ignore(span)))
            }
        }
    }

    fn for_name(&mut self) -> Binding {
        match self.eat(&TokenKind::Underscore) {
            Some(span) => Binding::Ignore(span),
            None => {
                let name = self.value_name("the name of a variable");
                self.declare(&name.text);
                Binding::Name(name)
            }
        }
    }
}
