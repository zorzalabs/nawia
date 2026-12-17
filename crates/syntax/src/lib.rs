//! The lexer, the syntax tree and the parser.

pub mod ast;
mod dump;
mod habits;
mod lexer;
mod parser;
mod token;

pub use dump::dump;
pub use lexer::{LEXER_CODES, Lexed, lex};
pub use parser::{PARSER_CODES, Parsed, parse};
pub use token::{Comment, CommentKind, Token, TokenKind};
