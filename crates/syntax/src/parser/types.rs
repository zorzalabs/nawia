//! Types.

use nawia_diagnostics::{Edit, Span};

use super::{Parser, errors};
use crate::TokenKind;
use crate::ast::{Name, Type, TypeKind};

/// What other languages call our types.
fn known_type(name: &str) -> Option<&'static str> {
    Some(match name {
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "isize" | "usize"
        | "integer" | "long" | "short" => "Int",
        "f32" | "f64" | "double" | "number" => "Float",
        "str" => "String",
        "boolean" => "Bool",
        "void" => "Unit",
        _ => return None,
    })
}

/// `point` and `my_point` give `Point` and `MyPoint`.
pub(super) fn capitalised(name: &str) -> String {
    let parts = name.split('_').filter(|part| !part.is_empty());
    let mut fixed = String::with_capacity(name.len());
    for part in parts {
        let (first, rest) = part.split_at(part.chars().next().map_or(0, char::len_utf8));
        fixed.push_str(&first.to_uppercase());
        fixed.push_str(rest);
    }
    fixed
}

impl Parser<'_> {
    pub(super) fn ty(&mut self) -> Type {
        let error = |span| Type {
            kind: TypeKind::Error,
            span,
        };
        self.nested(error, |p| {
            let mut ty = p.single_type();
            // `Int?` and `Int[]`
            while !p.at_line_start() {
                let start = ty.span.start;
                let after = Span::at(ty.span.end);
                let written = p.slice(ty.span).to_string();
                let (name, title) = match (p.peek(), p.peek_at(1)) {
                    (TokenKind::Question, _) => {
                        p.bump();
                        ("Option", "a type can't end with `?`")
                    }
                    (TokenKind::LeftBracket, TokenKind::RightBracket) => {
                        p.group(false, |_| {});
                        ("Array", "a type can't end with `[]`")
                    }
                    _ => break,
                };
                let span = p.since(start);
                let suffix = Span::new(after.start, span.end);
                let edits = vec![
                    Edit::new(Span::at(start), format!("{name}<")),
                    Edit::new(suffix, ">"),
                ];
                let example = format!("{name}<{written}>");
                p.report(errors::foreign_type(span, title, &example, edits));
                ty = wrap(name, vec![ty], span);
                if p.grow() {
                    ty.kind = TypeKind::Error;
                }
            }
            ty
        })
    }

    fn single_type(&mut self) -> Type {
        let start = self.span().start;
        match self.peek() {
            TokenKind::Upper | TokenKind::Lower => {
                let name = self.type_name("a type");
                let args = self.type_arguments();
                Type {
                    kind: TypeKind::Named { name, args },
                    span: self.since(start),
                }
            }
            TokenKind::Fn => {
                self.bump();
                let params = match self.peek() {
                    TokenKind::LeftParen => self.list(false, "a type", None, Self::ty),
                    _ => {
                        self.unexpected("`(`");
                        Vec::new()
                    }
                };
                let result = self.result_type().map(Box::new);
                Type {
                    kind: TypeKind::Function { params, result },
                    span: self.since(start),
                }
            }
            // `()` is a value. Its type has a name.
            TokenKind::LeftParen if *self.peek_at(1) == TokenKind::RightParen => {
                self.group(false, |_| {});
                let span = self.since(start);
                let edits = vec![Edit::new(span, "Unit")];
                let title = "the type of `()` is called `Unit`";
                self.report(errors::foreign_type(span, title, "Unit", edits));
                wrap("Unit", Vec::new(), span)
            }
            // `(Int, Int)` and `(Int)`
            TokenKind::LeftParen => {
                let mut items = self.list(false, "a type", None, Self::ty);
                let span = self.since(start);
                if items.len() == 1
                    && let Some(item) = items.pop()
                {
                    let edits = vec![
                        Edit::new(Span::new(start, item.span.start), ""),
                        Edit::new(Span::new(item.span.end, span.end), ""),
                    ];
                    let example = self.slice(item.span);
                    let title = "a type has no parentheses around it";
                    self.report(errors::foreign_type(span, title, example, edits));
                    return item;
                }
                self.report(errors::tuple_type(span));
                Type {
                    kind: TypeKind::Error,
                    span,
                }
            }
            TokenKind::LeftBracket if *self.peek_at(1) != TokenKind::RightBracket => {
                let item = self.group(false, Self::ty);
                let span = self.since(start);
                let example = format!("Array<{}>", self.slice(item.span));
                let edits = vec![
                    Edit::new(Span::new(start, start + 1), "Array<"),
                    Edit::new(Span::new(item.span.end, span.end), ">"),
                ];
                let title = "the type of a list is `Array`";
                self.report(errors::foreign_type(span, title, &example, edits));
                wrap("Array", vec![item], span)
            }
            _ => {
                self.unexpected("a type");
                Type {
                    kind: TypeKind::Error,
                    span: self.here(),
                }
            }
        }
    }

    /// Reads `<Int, String>` after the name of a type, if it is there.
    fn type_arguments(&mut self) -> Vec<Type> {
        let mut args = Vec::new();
        if self.at_line_start() || self.eat(&TokenKind::Less).is_none() {
            return args;
        }
        loop {
            args.push(self.ty());
            let comma = self.eat(&TokenKind::Comma).is_some();
            match self.peek() {
                TokenKind::Greater => {
                    self.bump();
                    return args;
                }
                // `let x: Array<Int>= []`. The longest token wins in the
                // lexer, so it gives `>=`, which has to be split here.
                TokenKind::GreaterEqual => {
                    let token = &mut self.tokens[self.pos];
                    token.kind = TokenKind::Equal;
                    token.span.start += 1;
                    return args;
                }
                _ if comma => {}
                _ => {
                    self.unexpected("`,` or `>`");
                    return args;
                }
            }
        }
    }

    /// Reads `-> T`, if it is there. `None` means that there is no result type.
    pub(super) fn result_type(&mut self) -> Option<Type> {
        if self.eat(&TokenKind::Arrow).is_some() {
            return Some(self.ty());
        }
        if !self.same_line(0) {
            return None;
        }
        let names_type = |kind: &TokenKind| matches!(kind, TokenKind::Upper | TokenKind::Lower);
        match self.peek() {
            // `fn f(): Int {`
            TokenKind::Colon if names_type(self.peek_at(1)) && self.same_line(1) => {
                // In `if x: foo()` style the body comes after the colon.
                let is_type = matches!(
                    self.peek_at(2),
                    TokenKind::LeftBrace
                        | TokenKind::Less
                        | TokenKind::Question
                        | TokenKind::LeftBracket
                );
                if !is_type {
                    return None;
                }
                let mut error = errors::wrong_symbol(self.span(), ":", "->");
                if self.touches(0) {
                    error.help[0].edits[0].replacement = " ->".to_string();
                }
                self.report(error);
                self.bump();
                Some(self.ty())
            }
            // `fn f() Int {`
            TokenKind::Upper => {
                self.report(errors::missing_arrow(self.span()));
                Some(self.ty())
            }
            TokenKind::Lower if *self.peek_at(1) == TokenKind::LeftBrace => {
                if matches!(self.text(), "then" | "do") {
                    return None;
                }
                self.report(errors::missing_arrow(self.span()));
                Some(self.ty())
            }
            _ => None,
        }
    }

    /// Reads a name that has to start with a capital letter. `what` is what it
    /// names.
    pub(super) fn type_name(&mut self, what: &str) -> Name {
        let span = self.span();
        let text = self.text();
        match self.peek() {
            TokenKind::Upper => {
                self.bump();
                Name {
                    text: text.to_string(),
                    span,
                }
            }
            TokenKind::Lower => {
                let fixed = capitalised(text);
                match known_type(text).filter(|_| what == "a type") {
                    Some(known) => {
                        self.report_habit(errors::foreign_type_name(span, text, known), text);
                        self.bump();
                        Name {
                            text: known.to_string(),
                            span,
                        }
                    }
                    None => {
                        self.report_habit(errors::needs_capital(span, what, &fixed), text);
                        self.bump();
                        Name { text: fixed, span }
                    }
                }
            }
            _ => self.missing_name(what),
        }
    }
}

fn wrap(name: &str, args: Vec<Type>, span: Span) -> Type {
    let name = Name {
        text: name.to_string(),
        span,
    };
    Type {
        kind: TypeKind::Named { name, args },
        span,
    }
}

#[cfg(test)]
mod tests {
    use super::capitalised;

    #[test]
    fn names_of_types() {
        assert_eq!(capitalised("point"), "Point");
        assert_eq!(capitalised("my_point"), "MyPoint");
    }
}
