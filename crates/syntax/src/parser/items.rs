//! Declarations, and the things they share: names, parameters and bodies.

use nawia_diagnostics::{Edit, Span, similar};

use super::{BracePlace, Parser, brackets, errors};
use crate::TokenKind;
use crate::ast::*;
use crate::habits::Found;

/// Words for "here comes a function" in other languages.
pub(super) const FUNCTION_WORDS: &[&str] = &["function", "func", "fun", "def"];
/// Words for "here comes a variable".
const VARIABLE_WORDS: &[&str] = &["const", "val", "final", "auto", "local", "mut"];
/// Words for "here comes a struct".
const STRUCT_WORDS: &[&str] = &["class", "record"];
/// Words in front of a declaration that say who may use it, and the like.
const NEEDLESS_WORDS: &[&str] = &[
    "pub",
    "public",
    "private",
    "protected",
    "export",
    "static",
    "async",
    "inline",
];
const IMPORT_WORDS: &[&str] = &["import", "use", "using", "include", "require", "from"];
/// The keywords that a statement or a declaration can start with.
const FIRST_KEYWORDS: &[&str] = &[
    "fn", "let", "var", "struct", "enum", "for", "while", "if", "match", "return",
];
/// Names that Nawia explains, unless the program declares them.
pub(super) const EXPLAINED_NAMES: &[&str] = &["null", "nil", "undefined", "not"];

impl Parser<'_> {
    pub(super) fn program(&mut self) -> Program {
        let mut items = Vec::new();
        // Statements outside of functions that come directly after each other.
        let mut strays: Vec<Span> = Vec::new();
        while *self.peek() != TokenKind::Eof {
            let before = self.pos;
            self.foreign_words();
            if *self.peek() == TokenKind::Eof {
                break;
            }
            if !self.starts_item() {
                let errors = self.found.len();
                let span = self.stray_statement();
                if self.found.len() == errors && self.pos > before {
                    strays.push(span);
                }
            } else {
                self.report_strays(&mut strays, before);
                items.extend(self.item());
                self.end_of_statement(None);
            }
            items.append(&mut self.misplaced);
            if self.pos == before {
                // At this level there can be no closing bracket.
                self.skip_one();
                self.skip_line();
            }
        }
        self.report_strays(&mut strays, self.pos);
        Program { items }
    }

    /// Declarations and statements in any order.
    pub(super) fn input(&mut self) -> (Program, Block) {
        let start = self.span().start;
        let mut items = Vec::new();
        let mut statements = Vec::new();
        while *self.peek() != TokenKind::Eof {
            let before = self.pos;
            if brackets::starts_declaration(&self.tokens, self.pos) {
                items.extend(self.item());
                self.end_of_statement(None);
            } else {
                let statement = self.statement();
                self.end_of_statement(Some(&statement));
                statements.push(statement);
            }
            items.append(&mut self.misplaced);
            if self.pos == before {
                // At this level there can be no closing bracket.
                self.skip_one();
                self.skip_line();
            }
        }
        let code = block_of(statements, self.since(start));
        (Program { items }, code)
    }

    fn starts_item(&self) -> bool {
        matches!(self.peek(), TokenKind::Let | TokenKind::Var)
            || brackets::starts_declaration(&self.tokens, self.pos)
    }

    /// Reads a statement that isn't in a function.
    fn stray_statement(&mut self) -> Span {
        let start = self.span().start;
        let starts_statement = self.peek().starts_expression()
            || matches!(self.peek(), TokenKind::While | TokenKind::For);
        if !starts_statement {
            self.unexpected("a declaration, such as `fn`,");
            self.skip_one();
            self.skip_line();
            return self.since(start);
        }
        let statement = self.statement();
        self.end_of_statement(Some(&statement));
        self.since(start)
    }

    fn report_strays(&mut self, strays: &mut Vec<Span>, end: usize) {
        // A `}` too many ends a function too early. That is reported, and the
        // code behind it only looks as if it was outside.
        let too_early = self.extra_braces.contains(&end);
        for span in strays.drain(..) {
            if !too_early {
                self.report_habit(errors::code_outside(span), "");
            }
        }
    }

    /// Reads a declaration.
    fn item(&mut self) -> Option<Item> {
        let start = self.span().start;
        let kind = match self.peek() {
            TokenKind::Struct => ItemKind::Struct(self.struct_item()),
            TokenKind::Enum => ItemKind::Enum(self.enum_item()),
            TokenKind::Fn => ItemKind::Function(self.function()),
            _ => {
                if *self.peek() == TokenKind::Var {
                    self.report_habit(errors::variable_outside(self.span()), "var");
                }
                ItemKind::Constant(self.constant()?)
            }
        };
        Some(Item {
            kind,
            span: self.since(start),
        })
    }

    /// Reports a declaration inside a function or struct, and keeps it as if it
    /// was outside.
    pub(super) fn misplaced_item(&mut self, place: &str) {
        let what = match self.peek() {
            TokenKind::Fn => "a function",
            TokenKind::Struct => "a struct",
            _ => "an enum",
        };
        self.report_habit(errors::declaration_inside(self.span(), what, place), what);
        // The code in it has nothing to do with the code around it.
        let outer = (self.newlines, self.before_block, self.in_guard);
        (self.newlines, self.before_block, self.in_guard) = (true, false, false);
        let item = self.nested(|_| None, Self::item);
        (self.newlines, self.before_block, self.in_guard) = outer;
        self.misplaced.extend(item);
    }

    fn constant(&mut self) -> Option<Constant> {
        match self.let_statement("the name of a constant").kind {
            StmtKind::Let {
                name, ty, value, ..
            } => {
                let name = match name {
                    Binding::Name(name) => name,
                    Binding::Ignore(span) => {
                        self.report(errors::bad_target(span, "`_`"));
                        return None;
                    }
                };
                Some(Constant { name, ty, value })
            }
            _ => None,
        }
    }

    fn function(&mut self) -> Function {
        self.bump();
        let name = self.value_name("the name of a function");
        self.declare(&name.text);
        self.own_type_parameters();
        let params = match self.peek() {
            TokenKind::LeftParen => self.parameters(),
            _ => {
                self.missing_parameters();
                Vec::new()
            }
        };
        let result = self.result_type();
        let body = self.body("a function");
        Function {
            name,
            params,
            result,
            body,
        }
    }

    /// Reads the parameters of a function, which need types.
    fn parameters(&mut self) -> Vec<Field> {
        let mut untyped = Vec::new();
        let params = self.list(false, "a parameter", None, |p| {
            let field = p.field("a parameter", &mut untyped);
            p.declare(&field.name.text);
            field
        });
        self.report_untyped("parameter", untyped);
        params
    }

    pub(super) fn missing_parameters(&mut self) {
        self.report(errors::missing_parameters(self.previous_end()));
        if !matches!(self.peek(), TokenKind::LeftBrace | TokenKind::Arrow) {
            // The body is missing as well, but one error is enough to start.
            self.stuck = Some(self.pos);
        }
    }

    fn report_untyped(&mut self, what: &str, untyped: Vec<Span>) {
        if !untyped.is_empty() {
            let names: Vec<_> = (untyped.iter())
                .map(|&span| (self.slice(span), span))
                .collect();
            self.report(errors::missing_types(what, &names));
        }
    }

    /// Reads `name: Type`. If there is no type, the name goes to `untyped`.
    fn field(&mut self, what: &str, untyped: &mut Vec<Span>) -> Field {
        // `int a` and `Int a`
        let is_name = |kind: &TokenKind| matches!(kind, TokenKind::Lower | TokenKind::Upper);
        if is_name(self.peek())
            && *self.peek_at(1) == TokenKind::Lower
            && self.same_line(1)
            && matches!(self.peek_at(2), TokenKind::Comma | TokenKind::RightParen)
        {
            let found = self.found.len();
            let ty = self.ty();
            // The name of the type may be wrong as well. One error is enough.
            self.found.truncate(found);
            let name = self.value_name(what);
            let fixed = match &ty.kind {
                TypeKind::Named { name, .. } => name.text.clone(),
                _ => "Int".to_string(),
            };
            let all = ty.span.to(name.span);
            let error = errors::type_before_name(ty.span, &name.text, all, &fixed);
            self.report_habit(error, "order");
            return Field { name, ty };
        }

        let name = self.value_name(what);
        let is_untyped = !name.is_missing()
            && matches!(self.peek(), kind if kind.is_closer() || *kind == TokenKind::Comma);
        let ty = if is_untyped {
            untyped.push(name.span);
            None
        } else if self.expect(
            &TokenKind::Colon,
            ":",
            "a `:` with a type",
            &[TokenKind::Equal],
        ) {
            Some(self.ty())
        } else {
            None
        };
        let ty = ty.unwrap_or(Type {
            kind: TypeKind::Error,
            span: self.here(),
        });
        Field { name, ty }
    }

    fn struct_item(&mut self) -> Struct {
        self.bump();
        let name = self.type_name("the name of a struct");
        self.own_type_parameters();
        let mut fields = Vec::new();
        let mut untyped = Vec::new();
        if self.starts_body("a list of fields in braces") {
            let start = self.span().start;
            let is_empty = self.peek_at(1).is_closer();
            let list = self.list(true, "a field", Some("fields"), |p| {
                if brackets::starts_declaration(&p.tokens, p.pos) {
                    p.misplaced_item("a struct");
                    // No comma is needed after a declaration.
                    if !p.peek().is_closer() && *p.peek() != TokenKind::Comma {
                        p.stuck = Some(p.pos);
                    }
                    return None;
                }
                if matches!(p.peek(), TokenKind::Let | TokenKind::Var) {
                    let why = "A field is only a name and a type. Whether it can change depends \
                               on the variable that holds the struct.";
                    p.needless_word(why);
                }
                Some(p.field("a field", &mut untyped))
            });
            fields.extend(list.into_iter().flatten());
            if is_empty {
                let error = errors::empty_declaration(
                    self.since(start),
                    "a struct needs at least one field",
                    "A struct holds values, and each of them has a name and a type.",
                );
                let name = &name.text;
                self.report(error.with_help(format!(
                    "add a field, as in `struct {name} {{ name: String }}`. For a type that \
                     holds nothing, write an enum with one variant: `enum {name} {{ {name} }}`"
                )));
            }
        }
        self.report_untyped("field", untyped);
        Struct { name, fields }
    }

    fn enum_item(&mut self) -> Enum {
        self.bump();
        let name = self.type_name("the name of an enum");
        self.own_type_parameters();
        let mut variants = Vec::new();
        if self.starts_body("a list of variants in braces") {
            let start = self.span().start;
            let is_empty = self.peek_at(1).is_closer();
            let list = self.list(true, "a variant", Some("variants"), |p| {
                if brackets::starts_declaration(&p.tokens, p.pos) {
                    p.misplaced_item("an enum");
                    if !p.peek().is_closer() && *p.peek() != TokenKind::Comma {
                        p.stuck = Some(p.pos);
                    }
                    return None;
                }
                Some(p.variant())
            });
            variants.extend(list.into_iter().flatten());
            if is_empty {
                let error = errors::empty_declaration(
                    self.since(start),
                    "an enum needs at least one variant",
                    "A value of an enum is always one of its variants, so this one could never \
                     have a value.",
                );
                let name = &name.text;
                self.report(error.with_help(format!(
                    "add the variants, as in `enum {name} {{ First, Second }}`"
                )));
            }
        }
        Enum { name, variants }
    }

    fn variant(&mut self) -> Variant {
        let start = self.span().start;
        let name = self.type_name("the name of a variant");
        let mut types = Vec::new();
        if *self.peek() == TokenKind::LeftParen && !self.at_line_start() {
            let start = self.span().start;
            let is_empty = self.peek_at(1).is_closer();
            types = self.list(false, "a type", None, |p| {
                // `Circle(radius: Float)`
                if *p.peek() == TokenKind::Lower && *p.peek_at(1) == TokenKind::Colon {
                    let why = "The values in a variant have no names. If they need some, put a \
                               struct in the variant.";
                    p.needless_label(why);
                }
                p.ty()
            });
            if is_empty {
                self.empty_parentheses(start);
            }
        }
        Variant {
            span: name.span.to(self.since(start)),
            name,
            types,
        }
    }

    /// `Null()` in an enum or a pattern.
    pub(super) fn empty_parentheses(&mut self, start: usize) {
        let span = self.since(start);
        let error = errors::empty_declaration(
            span,
            "a variant without values has no parentheses",
            "Parentheses hold the values of a variant.",
        );
        self.report(error.with_fix("leave them out", vec![Edit::new(span, "")]));
    }

    /// Whether the `{` of a declaration is there.
    fn starts_body(&mut self, wanted: &str) -> bool {
        if *self.peek() == TokenKind::LeftBrace {
            return true;
        }
        self.unexpected(wanted);
        // If it comes later on this line, something else is in the way.
        self.skip_to_brace()
    }

    /// Skips to a `{` on this line and returns whether there is one. Without
    /// one it stays where it is.
    pub(super) fn skip_to_brace(&mut self) -> bool {
        let start = self.pos;
        while !self.peek().is_closer() && self.same_line(0) {
            if *self.peek() == TokenKind::LeftBrace {
                return true;
            }
            self.skip_one();
        }
        self.pos = start;
        false
    }

    fn has_brace_on_line(&mut self) -> bool {
        let start = self.pos;
        let found = self.skip_to_brace();
        self.pos = start;
        found
    }

    /// `fn first<T>(...)`
    fn own_type_parameters(&mut self) {
        if *self.peek() != TokenKind::Less || !self.same_line(0) {
            return;
        }
        let start = self.span().start;
        while !self.peek().is_closer()
            && self.same_line(0)
            && !matches!(
                self.peek(),
                TokenKind::Greater | TokenKind::LeftParen | TokenKind::LeftBrace
            )
        {
            self.skip_one();
        }
        self.eat(&TokenKind::Greater);
        self.report_habit(errors::type_parameters(self.since(start)), "");
    }

    // Names.

    /// Reads a name that has to start with a lowercase letter. `what` is what
    /// it names, for the errors.
    pub(super) fn value_name(&mut self, what: &str) -> Name {
        let span = self.span();
        let text = self.text();
        match self.peek() {
            TokenKind::Lower => {
                self.bump();
                Name {
                    text: text.to_string(),
                    span,
                }
            }
            TokenKind::Upper => {
                let fixed = match text.chars().any(char::is_lowercase) {
                    true => text
                        .chars()
                        .take(1)
                        .flat_map(char::to_lowercase)
                        .chain(text.chars().skip(1))
                        .collect(),
                    false => text.to_lowercase(),
                };
                self.report_habit(errors::needs_lowercase(span, what, &fixed), text);
                self.bump();
                Name { text: fixed, span }
            }
            _ => self.missing_name(what),
        }
    }

    /// Handles something that is not a name at all.
    pub(super) fn missing_name(&mut self, what: &str) -> Name {
        let span = self.span();
        let text = self.text();
        let is_keyword = TokenKind::keyword(text).is_some();
        // `let match = 5`, but not a `let` with nothing behind it.
        let acts_as_name = matches!(
            self.peek_at(1),
            TokenKind::Equal
                | TokenKind::Colon
                | TokenKind::Comma
                | TokenKind::LeftParen
                | TokenKind::RightParen
                | TokenKind::In
        );
        if is_keyword && self.same_line(0) && acts_as_name {
            self.report(errors::keyword_as_name(span, text));
            self.bump();
            return Name {
                text: String::new(),
                span,
            };
        }
        self.unexpected(what);
        Name {
            text: String::new(),
            span: self.here(),
        }
    }

    /// Notes that the program declares this name.
    pub(super) fn declare(&mut self, name: &str) {
        if let Some(known) = EXPLAINED_NAMES.iter().find(|&&known| known == name)
            && !self.ordinary.contains(known)
            && !self.declared.contains(known)
        {
            self.declared.push(known);
        }
    }

    // Words from other languages.

    /// Handles words from other languages at the start of a declaration or a
    /// statement. Each one is replaced by the token that was meant.
    pub(super) fn foreign_words(&mut self) {
        loop {
            if self.misspelled_keyword(FIRST_KEYWORDS) {
                return;
            }
            let word = self.text();
            let span = self.span();
            let next_is_name = self.same_line(1)
                && matches!(
                    self.peek_at(1),
                    TokenKind::Lower | TokenKind::Upper | TokenKind::Underscore
                );
            // `const x = 5`, `int x = 5`, `const x: Int = 5`
            let declares = next_is_name
                && match self.peek_at(2) {
                    TokenKind::Equal => true,
                    TokenKind::Colon => VARIABLE_WORDS.contains(&word),
                    _ => false,
                };
            let is_lower = *self.peek() == TokenKind::Lower;
            if !is_lower
                && !(*self.peek() == TokenKind::Upper
                    && (declares || next_is_name && self.is_function_without_fn()))
            {
                return;
            }
            if declares {
                let title = match VARIABLE_WORDS.contains(&word) {
                    true => format!("Nawia doesn't use `{word}`"),
                    false => "a new variable starts with `let` or `var`".to_string(),
                };
                let error = errors::foreign_word(span, word, &title, "let");
                let error = error.with_explanation(
                    "`let` gives a value a name for good. `var` makes a variable that can change.",
                );
                self.report_habit(error, word);
                self.tokens[self.pos].kind = TokenKind::Let;
                return;
            }
            // `def main() { ... }`, `int add(int a, int b) { ... }`
            let is_function =
                FUNCTION_WORDS.contains(&word) || next_is_name && self.is_function_without_fn();
            if next_is_name && is_function {
                let title = "functions start with `fn`";
                self.report_habit(errors::foreign_word(span, word, title, "fn"), word);
                self.tokens[self.pos].kind = TokenKind::Fn;
                return;
            }
            // `switch x {` and `switch (x) {`
            let has_value =
                next_is_name || self.same_line(1) && *self.peek_at(1) == TokenKind::LeftParen;
            if word == "switch" && has_value && self.brace_on_line() {
                let title = "Nawia writes `switch` as `match`";
                self.report_habit(errors::foreign_word(span, word, title, "match"), word);
                self.tokens[self.pos].kind = TokenKind::Match;
                return;
            }
            if next_is_name && STRUCT_WORDS.contains(&word) {
                let error = errors::foreign_word(span, word, "Nawia has no classes", "struct");
                let error = error.with_explanation(
                    "A struct holds the data. Functions stand outside of it, and can be called \
                     with a dot if their first parameter is the struct.",
                );
                self.report_habit(error, word);
                self.tokens[self.pos].kind = TokenKind::Struct;
                return;
            }
            if self.same_line(1)
                && IMPORT_WORDS.contains(&word)
                && (next_is_name || *self.peek_at(1) == TokenKind::StringStart)
            {
                self.report_habit(errors::no_imports(span, word), "");
                self.bump();
                self.skip_line();
                continue;
            }
            let is_needless = self.same_line(1)
                && NEEDLESS_WORDS.contains(&word)
                && (matches!(
                    self.peek_at(1),
                    TokenKind::Fn | TokenKind::Struct | TokenKind::Enum | TokenKind::Let
                ) || next_is_name);
            if !is_needless {
                return;
            }
            self.needless_word("Everything in a program can be used everywhere in it.");
        }
    }

    /// Handles a word that is nearly a keyword, in a place where only that
    /// keyword makes sense, as in `whle x > 0 {`. It is reported and then read
    /// as the keyword. `keywords` are the ones that could stand here.
    pub(super) fn misspelled_keyword(&mut self, keywords: &[&'static str]) -> bool {
        if *self.peek() != TokenKind::Lower {
            return false;
        }
        let word = self.text();
        // These have a message of their own.
        let is_foreign = [FUNCTION_WORDS, VARIABLE_WORDS, STRUCT_WORDS, IMPORT_WORDS]
            .iter()
            .any(|words| words.contains(&word));
        if is_foreign || self.ordinary.contains(&word) {
            return false;
        }
        let Some(keyword) = similar(word, keywords.iter().copied()) else {
            return false;
        };
        let next_is_name = self.same_line(1)
            && matches!(self.peek_at(1), TokenKind::Lower | TokenKind::Underscore);
        // No correct code has a name directly in front of one of these.
        let value_follows = self.same_line(1)
            && matches!(
                self.peek_at(1),
                TokenKind::Lower
                    | TokenKind::Upper
                    | TokenKind::Int(_)
                    | TokenKind::Float(_)
                    | TokenKind::StringStart
                    | TokenKind::True
                    | TokenKind::False
                    | TokenKind::Bang
            );
        let (kind, fits) = match keyword {
            "fn" => (
                TokenKind::Fn,
                next_is_name && *self.peek_at(2) == TokenKind::LeftParen,
            ),
            "let" | "var" => (
                match keyword {
                    "let" => TokenKind::Let,
                    _ => TokenKind::Var,
                },
                next_is_name && matches!(self.peek_at(2), TokenKind::Equal | TokenKind::Colon),
            ),
            "struct" | "enum" => (
                match keyword {
                    "struct" => TokenKind::Struct,
                    _ => TokenKind::Enum,
                },
                self.same_line(1)
                    && *self.peek_at(1) == TokenKind::Upper
                    && *self.peek_at(2) == TokenKind::LeftBrace,
            ),
            "for" => (
                TokenKind::For,
                next_is_name && *self.peek_at(2) == TokenKind::In,
            ),
            "while" => (TokenKind::While, value_follows && self.brace_on_line()),
            "if" => (TokenKind::If, value_follows && self.brace_on_line()),
            "match" => (TokenKind::Match, value_follows && self.brace_on_line()),
            "return" => (TokenKind::Return, value_follows),
            "else" => (
                TokenKind::Else,
                self.same_line(1)
                    && matches!(self.peek_at(1), TokenKind::LeftBrace | TokenKind::If),
            ),
            "in" => (
                TokenKind::In,
                self.same_line(1) && self.peek_at(1).starts_expression(),
            ),
            _ => return false,
        };
        if !fits {
            return false;
        }
        self.report(errors::misspelled_keyword(self.span(), word, keyword));
        self.tokens[self.pos].kind = kind;
        true
    }

    /// Whether a `{` comes before the line ends.
    pub(super) fn brace_on_line(&self) -> bool {
        let rest = &self.tokens[self.pos + 1..];
        (rest.iter().take_while(|token| !token.newline_before))
            .any(|token| token.kind == TokenKind::LeftBrace)
    }

    /// Whether a word, a name, parentheses and a body come next. No correct code
    /// looks like this.
    fn is_function_without_fn(&self) -> bool {
        let open = self.pos + 2;
        if *self.peek_at(2) != TokenKind::LeftParen || !self.same_line(2) {
            return false;
        }
        let after = self.partners[open] + 1;
        (self.tokens.get(after)).is_some_and(|token| {
            !token.newline_before && matches!(token.kind, TokenKind::LeftBrace | TokenKind::Arrow)
        })
    }

    /// Reports the next token as a word that should go away, and steps over it.
    pub(super) fn needless_word(&mut self, why: &str) {
        let (word, span) = (self.text(), self.span());
        // What comes next starts the line now.
        let newline = self.tokens[self.pos].newline_before;
        let gap = Span::new(
            span.start,
            self.tokens[self.pos + 1].span.start.max(span.end),
        );
        self.report_habit(errors::needless_word(span, word, gap, why), word);
        self.bump();
        self.tokens[self.pos].newline_before |= newline;
    }

    /// Reports the `name:` in `f(name: 1)`, and steps over it.
    pub(super) fn needless_label(&mut self, why: &str) {
        let span = self.bump().to(self.bump());
        let gap = Span::new(span.start, self.span().start.max(span.end));
        let mut error = errors::not_needed(span, self.slice(span), why);
        error.help[0].edits[0].span = gap;
        self.report_habit(error, why);
    }

    // Bodies.

    /// Reads the block after `owner`, such as "a function". It explains it if
    /// the braces are missing, and then takes the statement that is there.
    pub(super) fn body(&mut self, owner: &str) -> Block {
        if *self.peek() == TokenKind::LeftBrace {
            return self.block();
        }
        if self.stuck == Some(self.pos) && self.skip_to_brace() {
            return self.block();
        }

        // `if a:`, `if a then`, `fn f() = 1`
        let end = self.previous_end();
        let is_intro = match self.peek() {
            TokenKind::Colon | TokenKind::FatArrow | TokenKind::Equal => self.same_line(0),
            TokenKind::Lower => self.same_line(0) && matches!(self.text(), "then" | "do"),
            _ => false,
        };
        let intro = is_intro.then(|| self.bump());
        if let Some(intro) = intro
            && *self.peek() == TokenKind::LeftBrace
        {
            let why = "The braces already show where the body starts.";
            self.report(errors::not_needed(intro, self.slice(intro), why));
            return self.block();
        }
        let nothing = Block {
            statements: Vec::new(),
            value: None,
            span: self.here(),
        };
        // After a bracket that was never closed, the rest is missing as well.
        let was_unclosed = self.pos.checked_sub(1).is_some_and(|previous| {
            let previous = &self.tokens[previous];
            previous.kind.is_closer() && previous.span.is_empty()
        });
        if self.stuck == Some(self.pos) || was_unclosed && self.peek().is_closer() {
            return nothing;
        }

        let starts_statement = self.peek().starts_expression()
            || matches!(
                self.peek(),
                TokenKind::Let | TokenKind::Var | TokenKind::While | TokenKind::For
            );
        let is_next_item = brackets::starts_declaration(&self.tokens, self.pos);
        let is_junk = !self.peek().is_closer() && !starts_statement && self.same_line(0);
        // In `while x y { }` the body is there, and only the `y` is wrong.
        let has_block = intro.is_none()
            && matches!(
                self.peek(),
                TokenKind::Lower | TokenKind::Upper | TokenKind::Int(_) | TokenKind::StringStart
            )
            && self.has_brace_on_line();
        if is_junk || has_block {
            self.unexpected("`{`");
            return match self.skip_to_brace() {
                true => self.block(),
                false => nothing,
            };
        }

        let main = intro.unwrap_or(Span::at(end));
        // With a `}` too many somewhere, only the `{` is missing. Put it here
        // and read the file again, so that everything else falls into place.
        if self.may_retry && self.missing_brace.is_none() && !self.extra_braces.is_empty() {
            let fix = match intro {
                Some(intro) => Edit::new(Span::new(end, intro.end), " {"),
                None => Edit::new(Span::at(end), " {"),
            };
            let error = errors::missing_braces(owner, Span::at(end), vec![fix]);
            let place = match intro {
                Some(_) => BracePlace::Replace(self.originals[self.pos - 1]),
                None => BracePlace::Before(self.originals[self.pos]),
            };
            self.missing_brace = Some((
                place,
                Found {
                    diagnostic: error,
                    habit: None,
                },
            ));
        }
        if !starts_statement || is_next_item {
            self.report_habit(errors::missing_braces(owner, main, Vec::new()), owner);
            return nothing;
        }

        let errors_before = self.found.len();
        let start = self.span();
        let new_line = self.tokens[self.pos].newline_before;
        let head = errors::indentation(self.source, end);
        let column = errors::indentation(self.source, start.start);
        let is_indented = new_line && self.newlines && column.len() > head.len();
        let mut statements = vec![self.statement()];
        // Python shows with the indentation what belongs together.
        while is_indented
            && self.at_line_start()
            && !self.peek().is_closer()
            && self.stuck != Some(self.pos)
            && errors::indentation(self.source, self.span().start) == column
            && !brackets::starts_declaration(&self.tokens, self.pos)
        {
            let before = self.pos;
            statements.push(self.statement());
            if self.pos == before {
                break;
            }
        }
        let body_end = self.previous_end().max(start.start);
        let (open, close) = match new_line {
            true => (" {".to_string(), format!("\n{head}}}")),
            false => (" { ".to_string(), " }".to_string()),
        };
        let open_at = match (intro, new_line) {
            (Some(intro), true) => Span::new(end, intro.end),
            (None, true) => Span::at(end),
            (_, false) => Span::new(end, start.start.max(end)),
        };
        let edits = vec![
            Edit::new(open_at, open),
            Edit::new(Span::at(body_end), close),
        ];
        // This comes first in the file, so it comes first in the list.
        let inner = self.found.split_off(errors_before);
        self.report_habit(errors::missing_braces(owner, main, edits), owner);
        self.found.extend(inner);
        block_of(statements, Span::new(start.start, body_end))
    }
}

/// Makes a block whose value is the last statement, if it is an expression.
pub(super) fn block_of(mut statements: Vec<Stmt>, span: Span) -> Block {
    let value = match statements.pop() {
        Some(Stmt {
            kind: StmtKind::Expr(value),
            ..
        }) => Some(Box::new(value)),
        other => {
            statements.extend(other);
            None
        }
    };
    Block {
        statements,
        value,
        span,
    }
}
