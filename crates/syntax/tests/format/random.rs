//! Random programs for the formatter.
//!
//! A program is made in two steps. First [`program`] writes code that is
//! correct but dense: one statement per line and one space between words.
//! Then [`mess`] changes what the formatter is free to change: spaces, line
//! breaks at places where the language allows them, empty lines and comments.
//! Both steps read their choices from a tape of bytes, so that proptest can
//! shrink a failing case by shrinking the tape.

use nawia_syntax::{TokenKind, lex};

/// Reads choices from a tape. When the tape ends, every choice is the first
/// one, and those are the ones that make no deeper code.
pub struct Tape<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Tape<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Tape { bytes, at: 0 }
    }

    fn pick(&mut self, choices: usize) -> usize {
        let byte = self.bytes.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        byte as usize % choices
    }

    fn one<'t>(&mut self, of: &[&'t str]) -> &'t str {
        of[self.pick(of.len())]
    }

    fn flip(&mut self) -> bool {
        self.pick(2) == 1
    }

    /// True about once in `times`, and never when the tape has ended.
    fn rarely(&mut self, times: usize) -> bool {
        self.pick(times) == times - 1
    }
}

const VALUES: &[&str] = &["a", "total", "xs", "name", "long_name_of_a_value", "_x"];
const FIELDS: &[&str] = &["x", "y", "items", "next_step"];
const TYPES: &[&str] = &["Int", "String", "Point", "Shape", "Bool"];
const VARIANTS: &[&str] = &["Circle", "Some", "Ok", "Empty", "LongVariantName"];
const NUMBERS: &[&str] = &["0", "7", "1_000", "0xff", "0b101", "2.5", "1e9", "3.25e-3"];
const STRINGS: &[&str] = &[
    "\"\"",
    "\"hello\"",
    "\"a \\\"quote\\\" and a \\{brace\\}\"",
    "\"tab\\tnew\\nline \\u{1F480}\"",
    "\"  spaces  stay  \"",
    "\"żółw // not a comment\"",
];

/// How deep code may nest. Deeper than this, only simple values are made.
const DEPTH: usize = 4;

/// Writes a whole program.
pub fn program(tape: &mut Tape) -> String {
    let mut out = String::new();
    for _ in 0..1 + tape.pick(5) {
        match tape.pick(6) {
            0 => {
                let fields = list(tape, 1, 4, field);
                out.push_str(&format!("struct {} {{ {fields} }}\n", tape.one(TYPES)));
            }
            1 => {
                let variants = list(tape, 1, 4, |tape| match tape.flip() {
                    true => tape.one(VARIANTS).to_string(),
                    false => {
                        let types = list(tape, 1, 3, |tape| ty(tape, 0));
                        format!("{}({types})", tape.one(VARIANTS))
                    }
                });
                out.push_str(&format!("enum {} {{ {variants} }}\n", tape.one(TYPES)));
            }
            2 => {
                let ty = match tape.flip() {
                    true => format!(": {}", ty(tape, 0)),
                    false => String::new(),
                };
                let value = expr(tape, 2, true);
                out.push_str(&format!("let {}{ty} = {value}\n", tape.one(VALUES)));
            }
            _ => {
                let params = list(tape, 0, 4, field);
                let result = match tape.flip() {
                    true => format!(" -> {}", ty(tape, 0)),
                    false => String::new(),
                };
                let body = block(tape, 0, false);
                out.push_str(&format!(
                    "fn {}({params}){result} {body}\n",
                    tape.one(VALUES)
                ));
            }
        }
    }
    out
}

/// Between `least` and `most` things with commas between them.
fn list(
    tape: &mut Tape,
    least: usize,
    most: usize,
    mut one: impl FnMut(&mut Tape) -> String,
) -> String {
    let count = least + tape.pick(most - least + 1);
    let mut items: Vec<String> = (0..count).map(|_| one(tape)).collect();
    // A comma after the last one is allowed.
    if count > 0 && tape.rarely(4) {
        items.push(String::new());
    }
    items.join(", ").trim_end().to_string()
}

fn field(tape: &mut Tape) -> String {
    format!("{}: {}", tape.one(FIELDS), ty(tape, 0))
}

fn ty(tape: &mut Tape, depth: usize) -> String {
    let choices = if depth >= 2 { 1 } else { 5 };
    match tape.pick(choices) {
        0 => tape.one(TYPES).to_string(),
        1 => format!("Array<{}>", ty(tape, depth + 1)),
        2 => format!("Map<String, {}>", ty(tape, depth + 1)),
        3 => format!("Option<{}>", ty(tape, depth + 1)),
        _ => {
            let params = list(tape, 0, 2, |tape| ty(tape, depth + 1));
            match tape.flip() {
                true => format!("fn({params}) -> {}", ty(tape, depth + 1)),
                false => format!("fn({params})"),
            }
        }
    }
}

/// A block. With `flat`, it stays on one line, as code in a string has to.
fn block(tape: &mut Tape, depth: usize, flat: bool) -> String {
    let count = match (flat || depth >= DEPTH, tape.pick(4)) {
        (true, n) => n % 2,
        (false, n) => n,
    };
    if count == 0 {
        return match tape.flip() {
            true => "{}".to_string(),
            false => "{ }".to_string(),
        };
    }
    if count == 1 {
        let inside = match tape.flip() {
            true => expr(tape, depth + 1, flat),
            false => statement(tape, depth + 1, flat),
        };
        return match flat || tape.flip() {
            true => format!("{{ {inside} }}"),
            false => format!("{{\n{inside}\n}}"),
        };
    }
    let mut out = "{\n".to_string();
    for _ in 0..count {
        out.push_str(&statement(tape, depth + 1, false));
        out.push('\n');
    }
    if tape.flip() {
        out.push_str(&expr(tape, depth + 1, false));
        out.push('\n');
    }
    out.push('}');
    out
}

fn statement(tape: &mut Tape, depth: usize, flat: bool) -> String {
    match tape.pick(9) {
        0 | 1 => {
            let keyword = tape.one(&["let", "var"]);
            let name = tape.one(&["a", "total", "_", "long_name_of_a_value"]);
            let ty = match tape.pick(3) {
                0 => format!(": {}", ty(tape, 0)),
                _ => String::new(),
            };
            format!("{keyword} {name}{ty} = {}", expr(tape, depth, flat))
        }
        2 => {
            let mut target = tape.one(VALUES).to_string();
            for _ in 0..tape.pick(3) {
                match tape.flip() {
                    true => target.push_str(&format!(".{}", tape.one(FIELDS))),
                    false => target.push_str(&format!("[{}]", expr(tape, DEPTH, flat))),
                }
            }
            let sign = tape.one(&["=", "+=", "-=", "*=", "/=", "%="]);
            format!("{target} {sign} {}", expr(tape, depth, flat))
        }
        3 => format!(
            "while {} {}",
            condition(tape, depth),
            block(tape, depth, flat)
        ),
        4 => {
            let names = match tape.pick(3) {
                0 => "(key, value)".to_string(),
                1 => "(_, value)".to_string(),
                _ => tape.one(&["i", "_", "item"]).to_string(),
            };
            let over = match tape.pick(3) {
                0 => format!("{}..{}", operand(tape, depth), operand(tape, depth)),
                1 => format!("{}..={}", operand(tape, depth), operand(tape, depth)),
                _ => condition(tape, depth),
            };
            format!("for {names} in {over} {}", block(tape, depth, flat))
        }
        5 => match tape.pick(4) {
            0 => "return".to_string(),
            1 => format!("return {}", expr(tape, depth, flat)),
            2 => "break".to_string(),
            _ => "continue".to_string(),
        },
        _ => expr(tape, depth, flat),
    }
}

/// What stands between a keyword and a block. A block of its own can't start
/// there.
fn condition(tape: &mut Tape, depth: usize) -> String {
    binary(tape, depth.max(DEPTH - 2), 2, true)
}

/// Any expression.
fn expr(tape: &mut Tape, depth: usize, flat: bool) -> String {
    binary(tape, depth, 2, flat)
}

/// A value without operators around it.
fn operand(tape: &mut Tape, depth: usize) -> String {
    binary(tape, depth, 7, true)
}

/// Operators of one strength, with stronger ones as their sides. The
/// strengths are those of the table in the specification.
fn binary(tape: &mut Tape, depth: usize, level: u8, flat: bool) -> String {
    let signs: &[&str] = match level {
        2 => &["||"],
        3 => &["&&"],
        4 => &["<", "<=", ">", ">=", "==", "!="],
        5 => &["+", "-"],
        6 => &["*", "/", "%"],
        _ => return prefix(tape, depth, flat),
    };
    let mut out = binary(tape, depth, level + 1, flat);
    if depth >= DEPTH {
        return out;
    }
    // Comparisons can't be chained.
    let most = if level == 4 { 2 } else { 4 };
    let count = match tape.pick(12) {
        n if n < most => n,
        _ => 0,
    };
    for _ in 0..count.min(most - 1) {
        let sign = tape.one(signs);
        out.push_str(&format!(" {sign} {}", binary(tape, depth, level + 1, flat)));
    }
    out
}

fn prefix(tape: &mut Tape, depth: usize, flat: bool) -> String {
    match tape.pick(8) {
        0 => format!("-{}", postfix(tape, depth, flat)),
        1 => format!("!{}", postfix(tape, depth, flat)),
        2 => format!("!!{}", postfix(tape, depth, flat)),
        _ => postfix(tape, depth, flat),
    }
}

fn postfix(tape: &mut Tape, depth: usize, flat: bool) -> String {
    let mut out = primary(tape, depth, flat);
    if depth >= DEPTH {
        return out;
    }
    for _ in 0..tape.pick(5) {
        match tape.pick(6) {
            0 => out.push_str(&format!(".{}", tape.one(FIELDS))),
            1 | 2 => {
                let args = list(tape, 0, 3, |tape| expr(tape, depth + 1, flat));
                out.push_str(&format!(".{}({args})", tape.one(VALUES)));
            }
            3 => {
                let args = list(tape, 0, 3, |tape| expr(tape, depth + 1, flat));
                out.push_str(&format!("({args})"));
            }
            4 => out.push_str(&format!("[{}]", expr(tape, depth + 1, flat))),
            _ => out.push('?'),
        }
    }
    out
}

fn primary(tape: &mut Tape, depth: usize, flat: bool) -> String {
    let choices = if depth >= DEPTH { 4 } else { 16 };
    match tape.pick(choices) {
        0 => tape.one(VALUES).to_string(),
        1 => tape.one(NUMBERS).to_string(),
        2 => tape.one(STRINGS).to_string(),
        3 => tape
            .one(&["true", "false", "()", "None", "Shape.Empty"])
            .to_string(),
        4 => format!("({})", expr(tape, depth + 1, flat)),
        5 => format!("[{}]", list(tape, 0, 5, |tape| expr(tape, depth + 1, flat))),
        6 => match tape.pick(4) {
            0 => "[:]".to_string(),
            _ => {
                let entries = list(tape, 1, 3, |tape| {
                    let key = tape.one(&["\"a\"", "1", "name", "true"]);
                    format!("{key}: {}", expr(tape, depth + 1, flat))
                });
                format!("[{entries}]")
            }
        },
        7 => {
            let fields = list(tape, 1, 3, |tape| {
                format!("{}: {}", tape.one(FIELDS), expr(tape, depth + 1, flat))
            });
            format!("{} {{ {fields} }}", tape.one(TYPES))
        }
        8 => {
            let args = list(tape, 1, 3, |tape| expr(tape, depth + 1, flat));
            format!("{}({args})", tape.one(VARIANTS))
        }
        9 | 10 => {
            let params = list(tape, 0, 3, |tape| match tape.pick(3) {
                0 => format!("{}: {}", tape.one(FIELDS), ty(tape, 1)),
                _ => tape.one(FIELDS).to_string(),
            });
            let result = match tape.pick(4) {
                0 => format!(" -> {}", ty(tape, 1)),
                _ => String::new(),
            };
            format!("fn({params}){result} {}", block(tape, depth + 1, flat))
        }
        11 | 12 => {
            let mut out = format!(
                "if {} {}",
                condition(tape, depth + 1),
                block(tape, depth + 1, flat)
            );
            for _ in 0..tape.pick(3) {
                let next = block(tape, depth + 1, flat);
                out.push_str(&format!(" else if {} {next}", condition(tape, depth + 1)));
            }
            if tape.flip() {
                out.push_str(&format!(" else {}", block(tape, depth + 1, flat)));
            }
            out
        }
        13 => {
            let arms = list(tape, 0, 4, |tape| {
                let guard = match tape.pick(4) {
                    0 => format!(" if {}", condition(tape, depth + 1)),
                    _ => String::new(),
                };
                let body = match tape.pick(4) {
                    0 => block(tape, depth + 1, true),
                    _ => expr(tape, depth + 1, true),
                };
                format!("{}{guard} => {body}", pattern(tape, 0))
            });
            format!("match {} {{ {arms} }}", condition(tape, depth + 1))
        }
        14 => {
            // Code in a string, which has to stay on one line.
            let code = expr(tape, (depth + 1).max(DEPTH - 1), true);
            let spaces = tape.one(&["", " ", "  "]);
            format!("\"value: {{{spaces}{code}{spaces}}}!\"")
        }
        _ => tape.one(STRINGS).to_string(),
    }
}

fn pattern(tape: &mut Tape, depth: usize) -> String {
    let mut out = single_pattern(tape, depth);
    if depth < 2 {
        for _ in 0..tape.pick(6).saturating_sub(3) {
            out.push_str(&format!(" | {}", single_pattern(tape, depth)));
        }
    }
    out
}

fn single_pattern(tape: &mut Tape, depth: usize) -> String {
    let choices = if depth >= 2 { 5 } else { 9 };
    match tape.pick(choices) {
        0 => "_".to_string(),
        1 => tape.one(VALUES).to_string(),
        2 => tape
            .one(&["0", "-1", "1_000", "0xff", "true", "false"])
            .to_string(),
        3 => tape.one(&["\"\"", "\"hi\"", "\"a \\\"b\\\"\""]).to_string(),
        4 => tape.one(&["1..10", "-5..=5", "0..=0xff"]).to_string(),
        5 => tape
            .one(&["None", "Shape.Empty", "LongVariantName"])
            .to_string(),
        6 | 7 => {
            let args = list(tape, 1, 3, |tape| pattern(tape, depth + 1));
            format!("{}({args})", tape.one(VARIANTS))
        }
        _ => {
            let mut fields = list(tape, 1, 3, |tape| match tape.flip() {
                true => tape.one(FIELDS).to_string(),
                false => format!("{}: {}", tape.one(FIELDS), pattern(tape, depth + 1)),
            });
            if tape.flip() {
                fields = format!("{}, ..", fields.trim_end_matches(','));
            }
            format!("{} {{ {fields} }}", tape.one(TYPES))
        }
    }
}

/// Changes the spaces, line breaks and comments of a program, but not what it
/// means.
pub fn mess(source: &str, tape: &mut Tape) -> String {
    use TokenKind::*;
    let tokens = lex(source).tokens;
    let mut out = String::new();
    let mut comments = 0;
    // How many strings are open. What is inside of a string is copied.
    let mut strings = 0_usize;
    let mut done = 0;
    for (index, token) in tokens.iter().enumerate() {
        let gap = &source[done..token.span.start];
        let was_in_string = strings > 0;
        match token.kind {
            StringStart => strings += 1,
            StringEnd => strings = strings.saturating_sub(1),
            _ => {}
        }
        let before = index.checked_sub(1).map(|index| &tokens[index].kind);
        if was_in_string {
            out.push_str(gap);
        } else if index == 0 {
            if tape.rarely(4) {
                out.push_str("// A comment at the very start.\n\n");
                comments += 1;
            }
        } else if gap.contains('\n') || token.kind == Eof {
            if tape.rarely(4) {
                out.push_str(&format!(
                    "{}// end {comments}",
                    tape.one(&[" ", "  ", "\t"])
                ));
                comments += 1;
            }
            out.push('\n');
            if token.kind != Eof {
                for _ in 0..tape.pick(8).saturating_sub(5) {
                    out.push('\n');
                }
                if tape.rarely(5) {
                    let slashes = tape.one(&["//", "///", "////"]);
                    out.push_str(&format!("  {slashes} line {comments}  \n"));
                    comments += 1;
                    if tape.rarely(3) {
                        out.push('\n');
                    }
                }
                out.push_str(tape.one(&["", "  ", "    ", "\t", "       "]));
            }
        } else {
            // A line can end where the code can't be finished, and before
            // what can only go on. See the newline rules in SPEC §2.
            let after_open = matches!(
                before,
                Some(
                    Comma
                        | LeftParen
                        | LeftBracket
                        | LeftBrace
                        | Plus
                        | Star
                        | Slash
                        | AndAnd
                        | OrOr
                        | EqualEqual
                        | Less
                        | Equal
                        | FatArrow
                        | Arrow
                        | Colon
                )
            );
            let before_close = matches!(token.kind, RightParen | RightBracket | RightBrace | Dot);
            if (after_open || before_close) && tape.rarely(5) {
                if tape.rarely(3) {
                    out.push_str(&format!(" // inside {comments}"));
                    comments += 1;
                }
                out.push('\n');
                if tape.rarely(6) {
                    out.push('\n');
                }
                out.push_str(tape.one(&["", "  ", "      "]));
            } else if gap.is_empty() {
                // Nothing between two tokens stays nothing: `a.b` and `f(x)`.
            } else {
                out.push_str(tape.one(&[" ", " ", "  ", "   "]));
            }
        }
        out.push_str(&source[token.span.start..token.span.end]);
        done = token.span.end;
    }
    out
}
