//! What can go wrong in the lexer, and the words for it.
//!
//! The lexer only notes [`Problem`]s. This file turns them into diagnostics at
//! the end. That keeps the state machine readable, and lets the lexer take a
//! problem back when it returns to an earlier place.

use nawia_diagnostics::{Diagnostic, Edit, Span};

use super::characters::{Lookalike, Reason, spell_in_ascii};
use crate::habits::Found;

/// The codes of all lexer errors. Each one has an entry in `docs/ERRORS.md`.
pub const LEXER_CODES: &[&str] = &[
    UNTERMINATED_STRING,
    WRONG_QUOTES,
    UNCLOSED_INTERPOLATION,
    UNKNOWN_ESCAPE,
    BAD_UNICODE_ESCAPE,
    BAD_NUMBER,
    NUMBER_TOO_BIG,
    UNKNOWN_CHARACTER,
    LOOKALIKE,
    NON_ASCII_NAME,
    SEMICOLON,
    BLOCK_COMMENT,
    HASH_COMMENT,
];

const UNTERMINATED_STRING: &str = "E0001";
const WRONG_QUOTES: &str = "E0002";
const UNCLOSED_INTERPOLATION: &str = "E0003";
const UNKNOWN_ESCAPE: &str = "E0004";
const BAD_UNICODE_ESCAPE: &str = "E0005";
const BAD_NUMBER: &str = "E0006";
const NUMBER_TOO_BIG: &str = "E0007";
const UNKNOWN_CHARACTER: &str = "E0008";
const LOOKALIKE: &str = "E0009";
const NON_ASCII_NAME: &str = "E0010";
const SEMICOLON: &str = "E0011";
const BLOCK_COMMENT: &str = "E0012";
const HASH_COMMENT: &str = "E0013";

/// A mistake and the exact place of it.
#[derive(Debug)]
pub(super) struct Problem {
    pub kind: ProblemKind,
    pub span: Span,
}

#[derive(Debug)]
pub(super) enum ProblemKind {
    /// The fix is there if we have a good guess where the string should end.
    UnterminatedString {
        fix: Option<Edit>,
    },
    WrongQuotes {
        edits: Vec<Edit>,
    },
    UnclosedInterpolation {
        fix: BraceFix,
    },
    UnknownEscape,
    BadUnicodeEscape(EscapeMistake),
    BadNumber {
        number: Span,
        mistake: NumberMistake,
        fix: Vec<Edit>,
    },
    NumberTooBig {
        is_float: bool,
    },
    UnknownCharacter {
        replacement: Option<&'static str>,
    },
    Lookalike(Lookalike),
    NonAsciiName,
    Semicolon {
        edit: Edit,
    },
    /// No edits means that code follows the comment, so `//` would hide it.
    BlockComment {
        edits: Vec<Edit>,
    },
    HashComment,
}

#[derive(Debug)]
pub(super) enum BraceFix {
    /// The `}` is missing here.
    Close(Edit),
    /// The `{` was meant as plain text.
    Escape,
    Unsure,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum EscapeMistake {
    NoBraces,
    Empty,
    NotHex,
    NoClosingBrace,
    NoSuchCharacter,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum NumberMistake {
    LettersAfter,
    NoExponent,
    TwoPoints,
    NothingAfterPoint,
    NothingBeforePoint,
    Underscore,
    NoDigits { radix: u32 },
    WrongDigit { radix: u32 },
    Octal,
    UppercasePrefix,
}

/// Turns the problems into diagnostics, in the order of the file.
pub(super) fn explain(source: &str, mut problems: Vec<Problem>) -> Vec<Found> {
    problems.sort_by_key(|problem| problem.span.start);
    let found = problems.into_iter().map(|problem| Found {
        habit: habit(source, &problem).map(str::to_string),
        diagnostic: diagnostic(source, problem),
    });
    found.collect()
}

/// For mistakes that repeat as a habit, the text that makes two of them the
/// same one.
fn habit<'s>(source: &'s str, problem: &Problem) -> Option<&'s str> {
    match problem.kind {
        ProblemKind::UnknownCharacter { .. }
        | ProblemKind::Lookalike(_)
        | ProblemKind::NonAsciiName
        | ProblemKind::WrongQuotes { .. } => Some(&source[problem.span.start..problem.span.end]),
        ProblemKind::Semicolon { .. }
        | ProblemKind::BlockComment { .. }
        | ProblemKind::HashComment => Some(""),
        _ => None,
    }
}

fn diagnostic(source: &str, problem: Problem) -> Diagnostic {
    let span = problem.span;
    let text = &source[span.start..span.end];
    match problem.kind {
        ProblemKind::UnterminatedString { fix } => {
            let error = Diagnostic::error(
                UNTERMINATED_STRING,
                "this string never ends",
                span,
                "it starts here",
            )
            .with_explanation(
                "A string has to end on the line where it starts. \
                 For a line break in the text, write `\\n`.",
            );
            match fix {
                Some(edit) if !edit.span.is_empty() => error.with_fix(
                    "a curly quote can't end this string, so use a plain one",
                    vec![edit],
                ),
                Some(edit) => error.with_fix("add the missing quote", vec![edit]),
                None => error.with_help("add a `\"` where the text should end"),
            }
        }
        ProblemKind::WrongQuotes { edits } => {
            let is_curly = text != "'";
            let label = match is_curly {
                true => "this is a curly quote",
                false => "this is a single quote",
            };
            let mut error = Diagnostic::error(
                WRONG_QUOTES,
                "strings need plain double quotes",
                span,
                label,
            );
            if is_curly {
                error = error.with_explanation(
                    "Web pages and text editors often turn plain quotes into curly ones.",
                );
            }
            error.with_fix("use `\"` on both sides", edits)
        }
        ProblemKind::UnclosedInterpolation { fix } => {
            let error = Diagnostic::error(
                UNCLOSED_INTERPOLATION,
                "this `{` in a string is never closed",
                span,
                "code starts here",
            )
            .with_explanation(
                "In a string, everything between `{` and `}` is code, and its value becomes \
                 part of the text. It has to end on the same line.",
            );
            match fix {
                BraceFix::Close(edit) => error.with_fix("close it after the code", vec![edit]),
                BraceFix::Escape => error.with_fix(
                    "if you want a plain brace in the text, write `\\{`",
                    vec![Edit::new(span, "\\{")],
                ),
                BraceFix::Unsure => error.with_help(
                    "add a `}` after the code, or write `\\{` if you want a plain brace in \
                     the text",
                ),
            }
        }
        ProblemKind::UnknownEscape => unknown_escape(span, text),
        ProblemKind::BadUnicodeEscape(mistake) => bad_unicode_escape(span, text, mistake),
        ProblemKind::BadNumber {
            number,
            mistake,
            fix,
        } => bad_number(span, text, &source[number.start..number.end], mistake, fix),
        ProblemKind::NumberTooBig { is_float: true } => Diagnostic::error(
            NUMBER_TOO_BIG,
            "this number is too big for a Float",
            span,
            "it doesn't fit",
        )
        .with_explanation("The biggest Float is about 1.8e308.")
        .with_help(match text.contains('e') {
            true => "check the power after the `e`. The highest one that fits is 308",
            false => "check the number of digits before the decimal point",
        }),
        ProblemKind::NumberTooBig { is_float: false } => int_too_big(span, text),
        ProblemKind::UnknownCharacter { replacement } => unknown_character(span, text, replacement),
        ProblemKind::Lookalike(found) => lookalike(span, text, found),
        ProblemKind::NonAsciiName => non_ascii_name(span, text),
        ProblemKind::Semicolon { edit } => Diagnostic::error(
            SEMICOLON,
            "Nawia doesn't use semicolons",
            span,
            "not needed",
        )
        .with_explanation("A statement ends where its line ends.")
        .with_fix(
            "leave it out, and put each statement on its own line",
            vec![edit],
        ),
        ProblemKind::BlockComment { edits } => {
            let error = Diagnostic::error(
                BLOCK_COMMENT,
                "Nawia has no `/* */` comments",
                span,
                "this looks like the start of one",
            );
            match edits.is_empty() {
                true => error.with_help(
                    "comments start with `//` and end with the line, so move this one to a \
                     line of its own",
                ),
                false => error.with_fix("start each line of the comment with `//`", edits),
            }
        }
        ProblemKind::HashComment => Diagnostic::error(
            HASH_COMMENT,
            "comments start with `//`",
            span,
            "this doesn't start a comment in Nawia",
        )
        .with_fix("write `//` instead", vec![Edit::new(span, "//")]),
    }
}

/// Also used by the parser, for a number that only fits with a `-`.
pub(crate) fn int_too_big(span: Span, text: &str) -> Diagnostic {
    let error = Diagnostic::error(
        NUMBER_TOO_BIG,
        "this number is too big for an Int",
        span,
        "it doesn't fit",
    )
    .with_explanation(
        "An Int holds whole numbers from -9223372036854775808 to 9223372036854775807.",
    );
    match text.starts_with("0x") || text.starts_with("0b") {
        true => error.with_help(
            "the biggest Int is `0x7fff_ffff_ffff_ffff`. For a number with all 64 bits set, \
             write `-1`",
        ),
        false => error.with_help("if it doesn't have to be exact, add `.0` to make it a Float"),
    }
}

fn unknown_escape(span: Span, text: &str) -> Diagnostic {
    let error = Diagnostic::error(
        UNKNOWN_ESCAPE,
        format!("Nawia doesn't know the escape `{text}`"),
        span,
        "a `\\` gives the next character a special meaning",
    )
    .with_explanation(
        "These exist: `\\n` `\\t` `\\r` `\\\"` `\\\\` `\\{` `\\}` `\\0` `\\u{1F480}`.",
    );
    let body = &text[1..];
    if let Some(digits) = body.strip_prefix('x')
        && digits.len() == 2
    {
        let fixed = format!("\\u{{{digits}}}");
        let message = format!("write the character's number as `{fixed}`");
        return error.with_fix(message, vec![Edit::new(span, fixed)]);
    }
    if body.starts_with(|c: char| c.is_alphanumeric() || c.is_whitespace()) {
        let backslash = Edit::new(Span::at(span.start), "\\");
        error.with_fix("for a plain backslash, write two", vec![backslash])
    } else {
        error.with_fix(
            "this character doesn't need a backslash",
            vec![Edit::new(Span::new(span.start, span.start + 1), "")],
        )
    }
}

fn bad_unicode_escape(span: Span, text: &str, mistake: EscapeMistake) -> Diagnostic {
    let label = match mistake {
        EscapeMistake::NoBraces => "the number has to be in braces",
        EscapeMistake::Empty => "the number is missing",
        EscapeMistake::NotHex => "this is not a hex number",
        EscapeMistake::NoClosingBrace => "the `}` is missing",
        EscapeMistake::NoSuchCharacter => "no character has this number",
    };
    let error = Diagnostic::error(
        BAD_UNICODE_ESCAPE,
        format!("`{text}` doesn't stand for a character"),
        span,
        label,
    )
    .with_explanation(
        "`\\u{...}` is the character with that number in Unicode, written in hex. \
         For example, `\\u{1F480}` is 💀.",
    );
    let digits = &text[2..];
    match mistake {
        EscapeMistake::NoBraces if digits.len() == 4 => error.with_fix(
            "put braces around the number",
            vec![Edit::new(
                Span::new(span.start + 2, span.end),
                format!("{{{digits}}}"),
            )],
        ),
        EscapeMistake::NoClosingBrace => {
            error.with_fix("close the brace", vec![Edit::new(Span::at(span.end), "}")])
        }
        EscapeMistake::NoBraces => error.with_help("put the number in braces, as in `\\u{41}`"),
        EscapeMistake::Empty => {
            error.with_help("write the number of the character between the braces")
        }
        EscapeMistake::NotHex => error.with_help(
            "write the number of the character. It has only the digits 0 to 9 and the letters \
             a to f",
        ),
        EscapeMistake::NoSuchCharacter => {
            let number = u32::from_str_radix(digits.trim_matches(['{', '}']), 16);
            error.with_help(match number {
                // These are the halves of pairs in UTF-16, another way to store text.
                Ok(0xD800..=0xDFFF) => {
                    "the numbers from D800 to DFFF are kept free. If this is one half of a \
                     pair, write the number of the whole character instead"
                }
                _ => "check the number. The highest one that a character has is 10FFFF",
            })
        }
    }
}

fn bad_number(
    span: Span,
    text: &str,
    number: &str,
    mistake: NumberMistake,
    fix: Vec<Edit>,
) -> Diagnostic {
    let error = |title: &str, label: &str| Diagnostic::error(BAD_NUMBER, title, span, label);
    match mistake {
        NumberMistake::LettersAfter => {
            let digits = number.strip_suffix(text).unwrap_or(number);
            error(
                &format!("`{number}` is not a number"),
                "this can't follow a number",
            )
            .with_help(format!(
                "if this is a name, start it with a letter. To multiply, write `{digits} * {text}`"
            ))
        }
        NumberMistake::NoExponent => error(
            &format!("there is no number after the `{text}`"),
            "a number has to follow",
        )
        .with_explanation("In a number, `e` means \"times ten to the power of\": `2e3` is 2000.0.")
        .with_help(format!(
            "write the power after it, as in `{number}3`, or leave out the `{text}`"
        )),
        NumberMistake::TwoPoints => error(
            "a number can't have two decimal points",
            "this is the second one",
        )
        .with_help("if this is text, such as a version number, put it in quotes"),
        NumberMistake::NothingAfterPoint => error(
            "a digit has to follow the decimal point",
            "nothing comes after it",
        )
        .with_fix("add a zero", fix),
        NumberMistake::NothingBeforePoint => error(
            "a digit has to come before the decimal point",
            "nothing comes before it",
        )
        .with_fix("add a zero", fix),
        NumberMistake::Underscore => error(
            "an `_` in a number has to be between two digits",
            "this one isn't",
        )
        .with_fix("leave it out", fix),
        NumberMistake::NoDigits { radix } => {
            let (name, example) = radix_words(radix);
            error(
                "this number has no digits",
                &format!("this starts a {name} number"),
            )
            .with_help(format!("put digits after it, as in `{example}`"))
        }
        NumberMistake::WrongDigit { radix } => {
            let (name, _) = radix_words(radix);
            error(
                &format!("`{number}` is not a {name} number"),
                &format!("`{text}` is not a {name} digit"),
            )
            .with_explanation(match radix {
                2 => "Binary numbers use only the digits 0 and 1.",
                _ => "Hex numbers use the digits 0 to 9 and the letters a to f.",
            })
            .with_help(match radix {
                2 => format!(
                    "replace the `{text}` with a 0 or a 1. If this should be a decimal number, \
                     leave out the `0b`"
                ),
                _ => format!("replace the `{text}` with a digit or with a letter from a to f"),
            })
        }
        NumberMistake::Octal => {
            let error = error("Nawia has no octal numbers", "this is an octal number");
            match fix.is_empty() {
                true => error.with_help("write it as a decimal number, or in hex with `0x`"),
                false => error.with_fix("write it as a decimal number", fix),
            }
        }
        NumberMistake::UppercasePrefix => error(
            &format!("the `{text}` in this number has to be lowercase"),
            "this is uppercase",
        )
        .with_fix(format!("write `{}`", text.to_lowercase()), fix),
    }
}

fn unknown_character(span: Span, text: &str, replacement: Option<&'static str>) -> Diagnostic {
    /// Enough to recognise what it is about.
    const SHOWN: usize = 10;
    let is_one = text.chars().nth(1).is_none();
    let title = match text.chars().next() {
        Some('`') => "Nawia doesn't use backticks".to_string(),
        Some(c) if c.is_control() => {
            format!("Nawia doesn't use the character {}", code_point(c))
        }
        _ if is_one => format!("Nawia doesn't use the character `{text}`"),
        _ if text.chars().nth(SHOWN).is_some() => {
            let start: String = text.chars().take(SHOWN).collect();
            format!("Nawia doesn't use the characters `{start}...`")
        }
        _ => format!("Nawia doesn't use `{text}`"),
    };
    let error = Diagnostic::error(
        UNKNOWN_CHARACTER,
        title,
        span,
        "this has no meaning outside of strings and comments",
    );
    match (text, replacement) {
        ("&", Some("&&")) => error.with_fix("for \"and\", write `&&`", vec![Edit::new(span, "&&")]),
        ("&", _) => error
            .with_explanation("Nawia has no references. Passing a value never copies its contents.")
            .with_fix("leave it out", vec![Edit::new(span, "")]),
        ("^", _) => error.with_help("for powers, use `pow`, as in `2.pow(8)`"),
        ("$", _) => error.with_help("to put a value into a string, write `\"hello {name}\"`"),
        ("'" | "`" | "‘" | "’" | "‛" | "＇", _) => {
            error.with_help("strings go between double quotes, as in `\"hello\"`")
        }
        ("@", _) => error
            .with_help("leave it out. If it is part of a text, put the text between double quotes"),
        _ => error.with_help("if this is text, put it between double quotes. If not, remove it"),
    }
}

fn lookalike(span: Span, text: &str, found: Lookalike) -> Diagnostic {
    let c = text.chars().next().unwrap_or_default();
    let code = code_point(c);
    let replacement = found.replacement;
    let edits = vec![Edit::new(span, replacement)];
    const COPIED: &str = "Characters like this often come along when code is copied from a web \
                          page or a document.";
    let error = |title: String, label: String| Diagnostic::error(LOOKALIKE, title, span, label);
    match found.reason {
        Reason::LooksTheSame => error(
            format!("this looks like `{replacement}`, but it's a different character"),
            format!("this is `{text}`, {code}"),
        )
        .with_explanation(COPIED)
        .with_fix(format!("use the plain `{replacement}`"), edits),
        Reason::OtherNotation => error(
            format!("Nawia writes `{text}` as `{replacement}`"),
            "this character has no meaning here".to_string(),
        )
        .with_fix(format!("write `{replacement}`"), edits),
        Reason::Hidden => {
            let (title, advice) = match replacement {
                "" => ("there is an invisible character here", "remove it"),
                _ => (
                    "this space is not a normal one",
                    "replace it with a normal space",
                ),
            };
            error(title.to_string(), format!("this is {code}"))
                .with_explanation(COPIED)
                .with_fix(advice, edits)
        }
    }
}

fn non_ascii_name(span: Span, name: &str) -> Diagnostic {
    // Point only at the first letters that are wrong.
    let start = name.find(|c: char| !c.is_ascii()).unwrap_or(0);
    let length = name[start..]
        .find(|c: char| c.is_ascii())
        .unwrap_or(name.len() - start);
    let wrong = &name[start..start + length];
    let spot = Span::new(span.start + start, span.start + start + length);
    let label = match wrong.chars().next() {
        // Some Greek and Cyrillic letters look exactly like a Latin one.
        Some(c @ '\u{370}'..='\u{52f}') if c != 'π' && spell_in_ascii(wrong).is_some() => {
            format!("this `{wrong}` is from another alphabet")
        }
        _ => format!("`{wrong}` can't be in a name"),
    };
    let error = Diagnostic::error(
        NON_ASCII_NAME,
        "names can only use the letters a to z",
        spot,
        label,
    )
    .with_explanation(
        "Capital letters, digits and `_` are fine too. Strings and comments can hold any text.",
    );
    match spell_in_ascii(name) {
        Some(plain) => error.with_fix(
            format!("write it as `{plain}`"),
            vec![Edit::new(span, plain)],
        ),
        None => error.with_help("spell the name with the letters a to z"),
    }
}

fn code_point(c: char) -> String {
    format!("U+{:04X}", c as u32)
}

/// The name of a way to write numbers, and an example of one.
fn radix_words(radix: u32) -> (&'static str, &'static str) {
    match radix {
        2 => ("binary", "0b1010"),
        _ => ("hex", "0xff"),
    }
}
