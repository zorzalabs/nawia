//! The lexer, the syntax tree and the parser.

mod lexer;
mod token;

pub use lexer::{LEXER_CODES, Lexed, lex};
pub use token::{Comment, CommentKind, Token, TokenKind};
