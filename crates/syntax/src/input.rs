//! Finds out whether a person who types code has finished.

use crate::{TokenKind, lex};

/// Whether more lines have to follow, because a bracket is still open, or the
/// last line ends where a statement can't. A string always ends on its line,
/// so an open one is a mistake, and waiting would not help.
pub fn needs_more(source: &str) -> bool {
    use TokenKind::*;
    let tokens = lex(source).tokens;
    let mut open = 0_i32;
    for token in &tokens {
        match token.kind {
            LeftParen | LeftBracket | LeftBrace => open += 1,
            RightParen | RightBracket | RightBrace => open -= 1,
            _ => {}
        }
    }
    let last = tokens.iter().rev().find(|token| token.kind != Eof);
    let is_cut = last.is_some_and(|token| {
        matches!(
            token.kind,
            Plus | Minus
                | Star
                | Slash
                | Percent
                | Bang
                | AndAnd
                | OrOr
                | Pipe
                | EqualEqual
                | BangEqual
                | Less
                | LessEqual
                | Greater
                | GreaterEqual
                | Equal
                | PlusEqual
                | MinusEqual
                | StarEqual
                | SlashEqual
                | PercentEqual
                | Comma
                | Colon
                | Dot
                | DotDot
                | DotDotEqual
                | Arrow
                | FatArrow
                | Else
                | In
        )
    });
    open > 0 || is_cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finished_or_not() {
        for source in [
            "fn f() {",
            "let xs = [1,",
            "print(",
            "1 +",
            "let x =",
            "if a { 1 } else",
            "match x {\n  1 => 2,",
            "fn f() { // }",
        ] {
            assert!(needs_more(source), "{source}");
        }
        for source in [
            "",
            "1 + 2",
            "fn f() { }",
            "print(\"(\")",
            "\"{f(1)}\"",
            "\"open",
            "return",
            "f())",
            "maybe?",
            "// {",
        ] {
            assert!(!needs_more(source), "{source}");
        }
    }
}
