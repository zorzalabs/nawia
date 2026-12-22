//! The words for everything that can go wrong in the parser.

use nawia_diagnostics::{Diagnostic, Edit, Span};

/// The codes of all parser errors. Each one has an entry in `docs/ERRORS.md`.
pub const PARSER_CODES: &[&str] = &[
    UNEXPECTED,
    TWO_STATEMENTS,
    UNCLOSED,
    EXTRA_CLOSER,
    MISSING_BRACES,
    MISSING_COMMA,
    ASSIGN_IN_EXPRESSION,
    CHAINED_COMPARISON,
    WORD_OPERATOR,
    NULL,
    FOREIGN_WORD,
    INCREMENT,
    MISSING_TYPE,
    CAPITAL,
    FOREIGN_CLOSURE,
    RANGE,
    EMPTY_INTERPOLATION,
    BAD_TARGET,
    MISPLACED,
    TERNARY,
    TOO_DEEP,
    FOREIGN_TYPE,
    BAD_PATTERN,
    STRUCT_LITERAL,
    EMPTY_DECLARATION,
    FOREIGN_FOR,
    TUPLE,
    MISSPELLED,
];

pub(super) const UNEXPECTED: &str = "E0101";
const TWO_STATEMENTS: &str = "E0102";
const UNCLOSED: &str = "E0103";
const EXTRA_CLOSER: &str = "E0104";
const MISSING_BRACES: &str = "E0105";
const MISSING_COMMA: &str = "E0106";
const ASSIGN_IN_EXPRESSION: &str = "E0107";
const CHAINED_COMPARISON: &str = "E0108";
const WORD_OPERATOR: &str = "E0109";
const NULL: &str = "E0110";
const FOREIGN_WORD: &str = "E0111";
const INCREMENT: &str = "E0112";
const MISSING_TYPE: &str = "E0113";
const CAPITAL: &str = "E0114";
const FOREIGN_CLOSURE: &str = "E0115";
const RANGE: &str = "E0116";
const EMPTY_INTERPOLATION: &str = "E0117";
const BAD_TARGET: &str = "E0118";
const MISPLACED: &str = "E0119";
const TERNARY: &str = "E0120";
const TOO_DEEP: &str = "E0121";
const FOREIGN_TYPE: &str = "E0122";
const BAD_PATTERN: &str = "E0123";
const STRUCT_LITERAL: &str = "E0124";
const EMPTY_DECLARATION: &str = "E0125";
const FOREIGN_FOR: &str = "E0126";
const TUPLE: &str = "E0127";
const MISSPELLED: &str = "E0128";

/// The spaces and tabs at the start of the line that an offset is on.
pub(super) fn indentation(source: &str, offset: usize) -> &str {
    // Looking back only a little keeps strange files with huge lines fast.
    let from = source.floor_char_boundary(offset.saturating_sub(2000));
    let line = match source[from..offset].rfind('\n') {
        Some(newline) => &source[from + newline + 1..],
        None if from == 0 => source,
        None => "",
    };
    let length = line.len() - line.trim_start_matches([' ', '\t']).len();
    &line[..length.min(80)]
}

// Brackets.

/// `opened` are the brackets that are missing their partner at this place, the
/// innermost first.
pub(super) fn unclosed(opened: &[(&str, Span)], edit: Edit) -> Diagnostic {
    let (bracket, span) = opened[0];
    let title = format!("this `{bracket}` is never closed");
    let mut error = Diagnostic::error(UNCLOSED, title, span, "it is opened here");
    for &(_, span) in &opened[1..] {
        error = error.with_label(span, "this one is never closed either");
    }
    let message = match opened.len() {
        1 => format!("add the missing `{}`", edit.replacement.trim()),
        _ => "add the missing brackets".to_string(),
    };
    error.with_fix(message, vec![edit])
}

/// Brackets in a row that close nothing.
pub(super) fn extra_closer(bracket: &str, spans: &[Span]) -> Diagnostic {
    let open = match bracket {
        ")" => "(",
        "]" => "[",
        _ => "{",
    };
    let mut error = Diagnostic::error(
        EXTRA_CLOSER,
        format!("this `{bracket}` closes nothing"),
        spans[0],
        format!("there is no open `{open}` for it"),
    );
    for &span in &spans[1..] {
        error = error.with_label(span, "nor for this one");
    }
    let edits = spans.iter().map(|&span| Edit::new(span, "")).collect();
    error.with_fix(
        format!("leave it out, or add a `{open}` where it is missing"),
        edits,
    )
}

/// `(a]`
pub(super) fn wrong_closer(
    span: Span,
    found: &str,
    open: Span,
    wanted: &'static str,
) -> Diagnostic {
    Diagnostic::error(
        EXTRA_CLOSER,
        format!("this should be a `{wanted}`, not a `{found}`"),
        span,
        "this is the wrong kind of bracket",
    )
    .with_label(open, "it has to close this one")
    .with_fix(format!("write `{wanted}`"), vec![Edit::new(span, wanted)])
}

// Something is missing, or in the way.

/// Something is missing between the code before `at` and the next line, or
/// before a closing bracket.
pub(super) fn missing(wanted: &str, after: Option<&str>, at: usize) -> Diagnostic {
    let title = match after {
        Some(after) => format!("{wanted} is missing after `{after}`"),
        None => format!("{wanted} is missing"),
    };
    let error = Diagnostic::error(UNEXPECTED, title, Span::at(at), "it should come here");
    const OPERATORS: [&str; 13] = [
        "+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">=", "&&", "||",
    ];
    match after {
        // `1 +` at the end of a line: the value may be missing, or the
        // operator may be one too many.
        Some(after) if wanted == "a value" && OPERATORS.contains(&after) => error.with_help(
            format!("write the value behind the `{after}`, or remove the `{after}`"),
        ),
        _ => error,
    }
}

pub(super) fn unexpected(found: &str, wanted: &str, span: Span) -> Diagnostic {
    let label = format!("{wanted} should be here");
    Diagnostic::error(UNEXPECTED, format!("{found} can't stand here"), span, label)
}

/// `x: Int = 5` and other things that go on after a complete statement.
pub(super) fn after_the_end(found: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        UNEXPECTED,
        format!("{found} can't stand here"),
        span,
        "the statement is complete before this",
    )
}

/// A symbol that was clearly meant to be another one.
pub(super) fn wrong_symbol(span: Span, found: &str, wanted: &str) -> Diagnostic {
    Diagnostic::error(
        UNEXPECTED,
        format!("this should be `{wanted}`, not `{found}`"),
        span,
        format!("`{wanted}` belongs here"),
    )
    .with_fix(format!("write `{wanted}`"), vec![Edit::new(span, wanted)])
}

/// `else` without an `if` before it.
pub(super) fn lonely_else(span: Span) -> Diagnostic {
    Diagnostic::error(
        UNEXPECTED,
        "`else` can't stand here",
        span,
        "there is no `if` right before this",
    )
    .with_help("an `else` follows directly after the `}` of an `if`")
}

/// Something that only has to go away.
pub(super) fn not_needed(span: Span, text: &str, why: &str) -> Diagnostic {
    Diagnostic::error(
        UNEXPECTED,
        format!("`{text}` can't stand here"),
        span,
        "not needed",
    )
    .with_explanation(why)
    .with_fix("leave it out", vec![Edit::new(span, "")])
}

pub(super) fn keyword_as_name(span: Span, keyword: &str) -> Diagnostic {
    Diagnostic::error(
        UNEXPECTED,
        format!("`{keyword}` can't be a name"),
        span,
        "this word has a fixed meaning in Nawia",
    )
    .with_help(format!("choose another name, such as `{keyword}_`"))
}

pub(super) fn missing_parameters(at: usize) -> Diagnostic {
    Diagnostic::error(
        UNEXPECTED,
        "a function needs parentheses after its name",
        Span::at(at),
        "they are missing here",
    )
    .with_explanation("Between them are the parameters. They are needed even if there are none.")
    .with_fix("add them", vec![Edit::new(Span::at(at), "()")])
}

/// `fn x { x + 1 }`
pub(super) fn bare_parameter(span: Span, name: &str, gap: Span) -> Diagnostic {
    Diagnostic::error(
        UNEXPECTED,
        "the parameters of a closure need parentheses",
        span,
        "they are missing around this",
    )
    .with_fix("add them", vec![Edit::new(gap, format!("({name})"))])
}

pub(super) fn missing_arrow(at: Span) -> Diagnostic {
    Diagnostic::error(
        UNEXPECTED,
        "`->` is missing before the result type",
        at,
        "this is the type of the result",
    )
    .with_fix("add it", vec![Edit::new(Span::at(at.start), "-> ")])
}

pub(super) fn two_statements(second: Span, gap: Span, indent: &str) -> Diagnostic {
    Diagnostic::error(
        TWO_STATEMENTS,
        "two statements on one line",
        second,
        "a second one starts here",
    )
    .with_explanation("A statement ends where its line ends.")
    .with_fix(
        "put it on its own line",
        vec![Edit::new(gap, format!("\n{indent}"))],
    )
}

/// `print "hello"`
pub(super) fn call_without_parentheses(name: &str, gap: Span, argument: Span) -> Diagnostic {
    Diagnostic::error(
        TWO_STATEMENTS,
        format!("`{name}` and a value stand next to each other"),
        argument,
        "nothing connects this to the code before it",
    )
    .with_fix(
        format!("to call `{name}`, put parentheses around the value"),
        vec![Edit::new(gap, "("), Edit::new(Span::at(argument.end), ")")],
    )
}

pub(super) fn missing_braces(owner: &str, at: Span, edits: Vec<Edit>) -> Diagnostic {
    let label = match at.is_empty() {
        true => "a `{` is missing here",
        false => "there should be a `{` here",
    };
    let error = Diagnostic::error(
        MISSING_BRACES,
        format!("the body of {owner} needs braces"),
        at,
        label,
    );
    match edits.is_empty() {
        true => error.with_help("put the body between `{` and `}`"),
        false => error.with_fix("put the body between `{` and `}`", edits),
    }
}

pub(super) fn missing_comma(at: usize) -> Diagnostic {
    Diagnostic::error(
        MISSING_COMMA,
        "a comma is missing",
        Span::at(at),
        "it should come here",
    )
    .with_fix("add a comma", vec![Edit::new(Span::at(at), ",")])
}

// Expressions.

/// `if x = 5`
pub(super) fn assign_for_equal(span: Span) -> Diagnostic {
    Diagnostic::error(
        ASSIGN_IN_EXPRESSION,
        "`=` doesn't compare two values",
        span,
        "this gives a variable a new value",
    )
    .with_explanation(
        "Giving a variable a new value is a statement of its own. It can't be a part of \
         something else.",
    )
    .with_fix("to compare, write `==`", vec![Edit::new(span, "==")])
}

/// `f(x += 1)`
pub(super) fn assign_in_expression(span: Span, text: &str) -> Diagnostic {
    Diagnostic::error(
        ASSIGN_IN_EXPRESSION,
        format!("`{text}` can't be used inside an expression"),
        span,
        "this changes a variable",
    )
    .with_explanation("Changing a variable is a statement of its own, and it has no value.")
    .with_help("do it on a line of its own, and then use the variable")
}

/// `Some(x) => total += x`
pub(super) fn assign_in_arm(operator: Span, text: &str, body: Span) -> Diagnostic {
    Diagnostic::error(
        ASSIGN_IN_EXPRESSION,
        format!("`{text}` after `=>` needs braces around it"),
        operator,
        "this changes a variable",
    )
    .with_explanation(
        "After `=>` comes an expression. Changing a variable is a statement, and a block turns \
         statements into an expression.",
    )
    .with_fix("put it in a block", braces_around(body))
}

pub(super) fn braces_around(span: Span) -> Vec<Edit> {
    vec![
        Edit::new(Span::at(span.start), "{ "),
        Edit::new(Span::at(span.end), " }"),
    ]
}

/// `a < b < c`. Each link is the second operator and the operand before it.
pub(super) fn chained_comparison(
    source: &str,
    first: Span,
    links: &[(Span, Span)],
    all: Span,
) -> Diagnostic {
    let text = |span: Span| &source[span.start..span.end];
    let mut error = Diagnostic::error(
        CHAINED_COMPARISON,
        "comparisons can't be chained",
        links[0].0,
        "this compares the result of the first comparison, which is a Bool",
    )
    .with_label(first, "the first comparison");
    for &(operator, _) in &links[1..] {
        error = error.with_label(operator, "and one more");
    }
    let edits: Vec<Edit> = links
        .iter()
        .map(|&(_, middle)| Edit::new(Span::at(middle.end), format!(" && {}", text(middle))))
        .collect();
    let is_short = text(all).len() <= 200 && !text(all).contains('\n');
    match is_short {
        true => error.with_fix("compare twice, and join both with `&&`", edits),
        false => error.with_help("compare twice, and join both with `&&`"),
    }
}

/// `a and b`
pub(super) fn word_operator(span: Span, word: &str, symbol: &str) -> Diagnostic {
    Diagnostic::error(
        WORD_OPERATOR,
        format!("Nawia writes \"{word}\" as `{symbol}`"),
        span,
        "this word has no meaning here",
    )
    .with_fix(format!("write `{symbol}`"), vec![Edit::new(span, symbol)])
}

/// `not a`. The edits depend on what comes after it.
pub(super) fn word_not(span: Span, edits: Vec<Edit>) -> Diagnostic {
    let mut error = word_operator(span, "not", "!");
    error.help[0].edits = edits;
    error
}

pub(super) fn null(span: Span, word: &str) -> Diagnostic {
    Diagnostic::error(
        NULL,
        format!("Nawia has no `{word}`"),
        span,
        "this name doesn't exist",
    )
    .with_explanation(
        "A value that may be missing has the type `Option`. It is either `Some(value)` or \
         `None`, and the compiler makes sure that you check which one.",
    )
    .with_fix(
        "if the type is an `Option`, write `None`",
        vec![Edit::new(span, "None")],
    )
}

/// A word that has another spelling in Nawia.
pub(super) fn foreign_word(span: Span, word: &str, title: &str, replacement: &str) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_WORD,
        title,
        span,
        format!("`{word}` has no meaning here"),
    )
    .with_fix(
        format!("write `{replacement}`"),
        vec![Edit::new(span, replacement)],
    )
}

/// A word that says something Nawia doesn't need to know. `gap` also covers
/// the spaces behind it.
pub(super) fn needless_word(span: Span, word: &str, gap: Span, why: &str) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_WORD,
        format!("Nawia doesn't use `{word}`"),
        span,
        "not needed",
    )
    .with_explanation(why)
    .with_fix("leave it out", vec![Edit::new(gap, "")])
}

pub(super) fn no_imports(span: Span, word: &str) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_WORD,
        "Nawia has no imports yet",
        span,
        format!("`{word}` has no meaning here"),
    )
    .with_explanation(
        "A program is one file. Everything in the standard library can be used right away.",
    )
    .with_help("remove this line")
}

/// `whle x > 0 {`: a word that is nearly a keyword, where only that keyword
/// makes sense.
pub(super) fn misspelled_keyword(span: Span, word: &str, keyword: &str) -> Diagnostic {
    Diagnostic::error(
        MISSPELLED,
        format!("this looks like a misspelled `{keyword}`"),
        span,
        format!("`{word}` has no meaning here"),
    )
    .with_fix(
        format!("did you mean `{keyword}`?"),
        vec![Edit::new(span, keyword)],
    )
}

/// `try { ... } catch (e) { ... }`
pub(super) fn try_catch(span: Span) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_WORD,
        "Nawia has no `try` and `catch`",
        span,
        "`try` has no meaning here",
    )
    .with_explanation(
        "Nothing is thrown in Nawia, so there is nothing to catch. A function that can fail \
         returns a `Result`, which is `Ok(value)` or `Err(error)`.",
    )
    .with_help(
        "use `match` to handle both cases, as in `match parse(text) { Ok(n) => ..., Err(e) => \
         ... }`. Or write `?` after a call to hand its error to the caller",
    )
}

/// `new Point(1, 2)`
pub(super) fn new_call(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_WORD,
        "Nawia doesn't use `new`",
        span,
        "not needed",
    )
    .with_explanation(
        "A struct is built from its name and its fields, as in `Point { x: 1, y: 2 }`. A \
         variant is written like a call: `Circle(1.0)`.",
    )
    .with_help(format!(
        "if `{name}` is a struct, write `{name} {{ ... }}` with a `name: value` for each field. \
         If it is a variant, only leave out the `new`"
    ))
}

/// `f"hello {name}"`
pub(super) fn string_prefix(span: Span, letter: &str) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_WORD,
        format!("a string needs no `{letter}` in front of it"),
        span,
        "not needed",
    )
    .with_explanation("Every string can hold values between `{` and `}`.")
    .with_fix("leave it out", vec![Edit::new(span, "")])
}

pub(super) fn power(span: Span) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_WORD,
        "Nawia has no operator `**`",
        span,
        "this has no meaning here",
    )
    .with_help("for powers, use `pow`, as in `2.pow(8)`")
}

pub(super) fn default_operator(span: Span) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_WORD,
        "Nawia has no operator `??`",
        span,
        "this has no meaning here",
    )
    .with_help("to replace a missing value, use `unwrap_or`, as in `name.unwrap_or(\"nobody\")`")
}

/// `i++`
pub(super) fn increment(span: Span, symbol: &str, edits: Vec<Edit>) -> Diagnostic {
    let sign = &symbol[..1];
    let word = match sign {
        "+" => "add",
        _ => "subtract",
    };
    let error = Diagnostic::error(
        INCREMENT,
        format!("Nawia has no `{symbol}`"),
        span,
        "this has no meaning here",
    );
    let advice = format!("to {word} one, write `{sign}= 1`");
    match edits.is_empty() {
        true => error.with_help(format!("{advice}, on a line of its own")),
        false => error.with_fix(advice, edits),
    }
}

/// `x => x + 1` and other ways to write a closure.
pub(super) fn foreign_closure(span: Span, edits: Vec<Edit>) -> Diagnostic {
    let error = Diagnostic::error(
        FOREIGN_CLOSURE,
        "closures are written with `fn`",
        span,
        "this is how another language writes them",
    );
    match edits.is_empty() {
        true => error.with_help("write `fn(x) { ... }`"),
        false => error.with_fix("write it like this", edits),
    }
}

pub(super) fn misplaced_range(span: Span) -> Diagnostic {
    Diagnostic::error(
        RANGE,
        "a range can't be used as a value",
        span,
        "this makes a range",
    )
    .with_explanation(
        "Ranges work only directly after `in`, as in `for i in 0..10`, and in patterns.",
    )
    .with_help("to get a part of an array or a string, use `slice`, as in `names.slice(0, 3)`")
}

pub(super) fn empty_interpolation(span: Span) -> Diagnostic {
    let brace = |at| Edit::new(Span::at(at), "\\");
    Diagnostic::error(
        EMPTY_INTERPOLATION,
        "there is no code between these braces",
        span,
        "a value should be in here",
    )
    .with_explanation(
        "In a string, `{` and `}` put a value into the text, as in `\"hello {name}\"`.",
    )
    .with_fix(
        "for plain braces in the text, write `\\{` and `\\}`",
        vec![brace(span.start), brace(span.end - 1)],
    )
}

pub(super) fn format_in_interpolation(span: Span) -> Diagnostic {
    Diagnostic::error(
        UNEXPECTED,
        "`:` can't stand here",
        span,
        "only an expression fits between the braces",
    )
    .with_help("to choose the number of digits, use `to_fixed`, as in `\"{price.to_fixed(2)}\"`")
}

pub(super) fn bad_target(span: Span, what: &str) -> Diagnostic {
    Diagnostic::error(
        BAD_TARGET,
        format!("{what} can't get a new value"),
        span,
        "this is not a variable",
    )
    .with_explanation(
        "Only a variable can change, or a field or an element of one: `x = 1`, `point.x = 1.0`, \
         `names[0] = \"Ada\"`.",
    )
    .with_help(
        "to compare the two sides, write `==`. To store the value on the right, put a variable \
         on the left",
    )
}

/// `_ = f()`
pub(super) fn underscore_target(span: Span) -> Diagnostic {
    Diagnostic::error(
        BAD_TARGET,
        "`_` is not a variable",
        span,
        "this can't get a new value",
    )
    .with_fix(
        "to drop a value on purpose, write `let _ =`",
        vec![Edit::new(Span::at(span.start), "let ")],
    )
}

pub(super) fn ternary(span: Span) -> Diagnostic {
    Diagnostic::error(
        TERNARY,
        "Nawia has no `? :`",
        span,
        "after a value, `?` passes an error on",
    )
    .with_help("`if` has a value, so write `if condition { a } else { b }`")
}

pub(super) fn too_deep(span: Span) -> Diagnostic {
    Diagnostic::error(
        TOO_DEEP,
        "this code is nested too deeply",
        span,
        "the compiler gives up here",
    )
    .with_help("split it up, with variables or functions for the parts")
}

pub(super) fn tuple(span: Span) -> Diagnostic {
    Diagnostic::error(
        TUPLE,
        "Nawia has no tuples",
        span,
        "more than one value in parentheses",
    )
    .with_help("use a struct, which also gives each value a name, or an array")
}

/// `fn f() -> (Int, Int)`
pub(super) fn tuple_type(span: Span) -> Diagnostic {
    Diagnostic::error(
        TUPLE,
        "Nawia has no tuples",
        span,
        "more than one type in parentheses",
    )
    .with_help("use a struct, which also gives each value a name, or an array")
}

/// `Point { x, y }`
pub(super) fn short_field(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        STRUCT_LITERAL,
        format!("the field `{name}` needs a value"),
        span,
        "there is no short form for this",
    )
    .with_fix(
        "write the name and the value",
        vec![Edit::new(Span::at(span.end), format!(": {name}"))],
    )
}

pub(super) fn empty_literal(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        STRUCT_LITERAL,
        format!("`{name}` needs a value for each field"),
        span,
        "there is nothing between the braces",
    )
    .with_help(format!("write `{name} {{ field: value }}`"))
}

pub(super) fn spread(span: Span) -> Diagnostic {
    Diagnostic::error(
        STRUCT_LITERAL,
        "a struct literal names every field",
        span,
        "`..` can't fill in the others",
    )
    .with_help("to change some fields, start with a copy: `var b = a`, and then `b.x = 1.0`")
}

// Names, types and patterns.

/// `fn add(a, b)`
pub(super) fn missing_types(what: &str, names: &[(&str, Span)]) -> Diagnostic {
    let (name, span) = names[0];
    let title = match names.len() {
        1 => format!("the {what} `{name}` has no type"),
        _ => format!("these {what}s have no type"),
    };
    let mut error = Diagnostic::error(MISSING_TYPE, title, span, "its type is missing");
    for &(_, span) in &names[1..] {
        error = error.with_label(span, "its type is missing");
    }
    error.with_help(format!(
        "write the type after the name, as in `{name}: Int`"
    ))
}

/// `fn add(Int a)`
pub(super) fn type_before_name(ty: Span, name: &str, all: Span, fixed: &str) -> Diagnostic {
    Diagnostic::error(
        MISSING_TYPE,
        "the type comes after the name",
        ty,
        format!("this is in front of `{name}`"),
    )
    .with_fix(
        "write the name, a colon and the type",
        vec![Edit::new(all, format!("{name}: {fixed}"))],
    )
}

pub(super) fn needs_lowercase(span: Span, what: &str, fixed: &str) -> Diagnostic {
    Diagnostic::error(
        CAPITAL,
        format!("{what} has to start with a lowercase letter"),
        span,
        "this starts with a capital",
    )
    .with_explanation(
        "Types and variants start with a capital letter, and everything else with a lowercase \
         one. So it is always clear which is which.",
    )
    .with_fix(format!("write `{fixed}`"), vec![Edit::new(span, fixed)])
}

pub(super) fn needs_capital(span: Span, what: &str, fixed: &str) -> Diagnostic {
    Diagnostic::error(
        CAPITAL,
        format!("{what} has to start with a capital letter"),
        span,
        "this starts with a lowercase letter",
    )
    .with_explanation(
        "Types and variants start with a capital letter, and everything else with a lowercase \
         one. So it is always clear which is which.",
    )
    .with_fix(format!("write `{fixed}`"), vec![Edit::new(span, fixed)])
}

/// `string`, `bool` or `i32`, which Nawia has under another name.
pub(super) fn foreign_type_name(span: Span, name: &str, fixed: &str) -> Diagnostic {
    Diagnostic::error(
        CAPITAL,
        format!("there is no type `{name}`"),
        span,
        "Nawia has another name for it",
    )
    .with_fix(format!("write `{fixed}`"), vec![Edit::new(span, fixed)])
}

/// `Int[]`, `Int?` and `()`.
pub(super) fn foreign_type(span: Span, title: &str, example: &str, edits: Vec<Edit>) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_TYPE,
        title,
        span,
        "this is how another language writes it",
    )
    .with_fix(format!("write `{example}`"), edits)
}

pub(super) fn type_parameters(span: Span) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_TYPE,
        "your own type parameters don't work yet",
        span,
        "this would make it generic",
    )
    .with_explanation(
        "For now, only built-in types such as `Array<Int>` take other types. This is planned \
         for later.",
    )
    .with_help("write it for one exact type")
}

pub(super) fn bad_pattern(span: Span, title: &str, label: &str) -> Diagnostic {
    Diagnostic::error(BAD_PATTERN, title, span, label)
}

/// `struct Empty {}`
pub(super) fn empty_declaration(span: Span, title: &str, why: &str) -> Diagnostic {
    Diagnostic::error(EMPTY_DECLARATION, title, span, "there is nothing in here")
        .with_explanation(why)
}

/// The names of a `for` loop are not one name, or two in parentheses.
pub(super) fn foreign_for(span: Span, label: &str) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_FOR,
        "a `for` loop walks through something",
        span,
        label,
    )
}

/// `for (x in names)`
pub(super) fn for_in_parentheses(open: Span, close: Span) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_FOR,
        "the start of a `for` loop has no parentheses",
        open,
        "not needed",
    )
    .with_fix(
        "leave them out",
        vec![Edit::new(open, ""), Edit::new(close, "")],
    )
}

/// `for (i = 0; i < 10; i++)`
pub(super) fn counting_for(span: Span) -> Diagnostic {
    Diagnostic::error(
        FOREIGN_FOR,
        "a `for` loop walks through something",
        span,
        "this is how another language counts",
    )
    .with_explanation("It takes one item after the other, and has no counter of its own.")
    .with_help(
        "to count, write `for i in 0..10 { ... }`. To walk through an array, write `for name \
         in names { ... }`",
    )
}

// Code in the wrong place.

pub(super) fn code_outside(span: Span) -> Diagnostic {
    Diagnostic::error(
        MISPLACED,
        "this code is outside of every function",
        span,
        "this would never run",
    )
    .with_explanation("A program starts with the function `main`.")
    .with_help("put it into `fn main() { ... }`")
}

pub(super) fn variable_outside(span: Span) -> Diagnostic {
    Diagnostic::error(
        MISPLACED,
        "a variable can't stand outside of functions",
        span,
        "this makes a variable",
    )
    .with_explanation(
        "Outside of functions there are only constants, which never change. So a function can \
         depend only on what it is given.",
    )
    .with_fix("for a constant, write `let`", vec![Edit::new(span, "let")])
}

pub(super) fn declaration_inside(span: Span, what: &str, place: &str) -> Diagnostic {
    let error = Diagnostic::error(
        MISPLACED,
        format!("{what} can't be declared inside {place}"),
        span,
        "this has to stand on its own",
    );
    match (what, place) {
        ("a function", "a struct") => error
            .with_explanation(
                "A struct holds only values. A function whose first parameter is the struct \
                 can still be called with a dot, like a method.",
            )
            .with_help(
                "move it out of the struct and give it the struct as its first parameter: \
                 `fn area(shape: Shape)`. Then `shape.area()` calls it",
            ),
        ("a function", _) => {
            error.with_help("move it out, or make a closure: `let name = fn(x: Int) { ... }`")
        }
        _ => error.with_help("move it out"),
    }
}

/// `let x = while ...`
pub(super) fn statement_as_value(span: Span, keyword: &str, all: Span) -> Diagnostic {
    Diagnostic::error(
        MISPLACED,
        format!("`{keyword}` can't be used as a value"),
        span,
        "a value should be here",
    )
    .with_explanation("This is a statement. A block turns statements into an expression.")
    .with_fix("put it in a block", braces_around(all))
}
