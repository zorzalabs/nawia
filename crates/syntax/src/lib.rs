//! The lexer, the syntax tree and the parser.

pub mod ast;
mod dump;
mod format;
mod habits;
mod input;
mod lexer;
mod parser;
mod token;

pub use dump::dump;
pub use format::format;
pub use input::needs_more;
pub use lexer::{LEXER_CODES, Lexed, lex};
pub use parser::{PARSER_CODES, Parsed, ParsedInput, parse, parse_input};
pub use token::{Comment, CommentKind, Token, TokenKind};
