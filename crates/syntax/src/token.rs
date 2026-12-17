use nawia_diagnostics::Span;

/// The smallest piece of a program that means something: a word, a number, a
/// symbol, or a part of a string.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    /// What it is.
    pub kind: TokenKind,
    /// Where it is. Empty for tokens the lexer made up to repair a mistake,
    /// and for the end of the file.
    pub span: Span,
    /// Whether a newline stands between the token before it and this one. What
    /// that means depends on the context, so the parser decides.
    pub newline_before: bool,
}

/// The kinds of tokens. The text of a name isn't stored, because its span says
/// where to find it.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// A whole number without its sign. It is at most 2^63, which is one more
    /// than the biggest `Int`. That one is only right after a `-`, which the
    /// parser checks, since the lexer doesn't know what a `-` belongs to.
    Int(u64),
    /// A number with a decimal point or an exponent.
    Float(f64),
    /// A number with a mistake in it. The mistake is already reported.
    BadNumber,

    /// The quote that opens a string. Then come any number of `Text` tokens
    /// and interpolations, and always a `StringEnd`.
    StringStart,
    /// Plain text in a string, with the escapes already replaced.
    Text(String),
    /// The `{` before the code in a string.
    InterpolationStart,
    /// The `}` after the code in a string.
    InterpolationEnd,
    /// The quote that closes a string.
    StringEnd,

    /// A name that starts with a lowercase letter or `_`.
    Lower,
    /// A name that starts with an uppercase letter.
    Upper,
    /// `_` on its own.
    Underscore,

    /// `break`
    Break,
    /// `continue`
    Continue,
    /// `else`
    Else,
    /// `enum`
    Enum,
    /// `false`
    False,
    /// `fn`
    Fn,
    /// `for`
    For,
    /// `if`
    If,
    /// `in`
    In,
    /// `let`
    Let,
    /// `match`
    Match,
    /// `return`
    Return,
    /// `struct`
    Struct,
    /// `true`
    True,
    /// `var`
    Var,
    /// `while`
    While,

    /// `(`
    LeftParen,
    /// `)`
    RightParen,
    /// `[`
    LeftBracket,
    /// `]`
    RightBracket,
    /// `{` outside of strings
    LeftBrace,
    /// `}` outside of strings
    RightBrace,
    /// `,`
    Comma,
    /// `:`
    Colon,
    /// `.`
    Dot,
    /// `..`
    DotDot,
    /// `..=`
    DotDotEqual,
    /// `?`
    Question,
    /// `->`
    Arrow,
    /// `=>`
    FatArrow,
    /// `|`
    Pipe,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// `!`
    Bang,
    /// `&&`
    AndAnd,
    /// `||`
    OrOr,
    /// `==`
    EqualEqual,
    /// `!=`
    BangEqual,
    /// `<`
    Less,
    /// `<=`
    LessEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterEqual,
    /// `=`
    Equal,
    /// `+=`
    PlusEqual,
    /// `-=`
    MinusEqual,
    /// `*=`
    StarEqual,
    /// `/=`
    SlashEqual,
    /// `%=`
    PercentEqual,

    /// Characters that mean nothing in Nawia. They are already reported.
    Unknown,
    /// The end of the file. Always the last token.
    Eof,
}

impl TokenKind {
    /// The keyword with this spelling.
    pub(crate) fn keyword(word: &str) -> Option<TokenKind> {
        Some(match word {
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "else" => TokenKind::Else,
            "enum" => TokenKind::Enum,
            "false" => TokenKind::False,
            "fn" => TokenKind::Fn,
            "for" => TokenKind::For,
            "if" => TokenKind::If,
            "in" => TokenKind::In,
            "let" => TokenKind::Let,
            "match" => TokenKind::Match,
            "return" => TokenKind::Return,
            "struct" => TokenKind::Struct,
            "true" => TokenKind::True,
            "var" => TokenKind::Var,
            "while" => TokenKind::While,
            _ => return None,
        })
    }

    /// Whether an expression can end with this token.
    pub(crate) fn ends_expression(&self) -> bool {
        use TokenKind::*;
        matches!(
            self,
            Int(_)
                | Float(_)
                | BadNumber
                | StringEnd
                | Lower
                | Upper
                | True
                | False
                | RightParen
                | RightBracket
                | RightBrace
                | Question
        )
    }
}

impl TokenKind {
    /// Whether an expression can start with this token.
    pub(crate) fn starts_expression(&self) -> bool {
        use TokenKind::*;
        matches!(
            self,
            Int(_)
                | Float(_)
                | BadNumber
                | StringStart
                | Lower
                | Upper
                | True
                | False
                | LeftParen
                | LeftBracket
                | LeftBrace
                | Minus
                | Bang
                | If
                | Match
                | Fn
                | Return
                | Break
                | Continue
        )
    }

    /// Whether this token ends a group, or the file. Nothing but the code that reads the group may step over it.
    pub(crate) fn is_closer(&self) -> bool {
        use TokenKind::*;
        matches!(
            self,
            RightParen | RightBracket | RightBrace | InterpolationEnd | Eof
        )
    }

    /// Whether a line that starts with this token belongs to the line before,
    /// as in rule 3 about newlines in the spec, or can't start anything.
    pub(crate) fn continues_line(&self) -> bool {
        use TokenKind::*;
        self.is_closer()
            || matches!(
                self,
                Dot | Else
                    | Star
                    | Slash
                    | Percent
                    | Plus
                    | Less
                    | LessEqual
                    | Greater
                    | GreaterEqual
                    | EqualEqual
                    | BangEqual
                    | AndAnd
                    | OrOr
                    | DotDot
                    | DotDotEqual
                    | Comma
                    | Colon
                    | Equal
                    | FatArrow
                    | Arrow
                    | Pipe
            )
    }
}

/// A comment. The parser never sees comments, but the formatter puts them back
/// and editors show the documentation ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    /// What kind it is.
    pub kind: CommentKind,
    /// The whole comment, with its `//` and without the line ending.
    pub span: Span,
}

/// The kinds of comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentKind {
    /// `// like this`
    Line,
    /// `/// like this`
    Doc,
    /// Written the way another language does it, so it is already reported.
    Foreign,
}
