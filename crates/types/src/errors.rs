//! The words for everything that the checker can find.

use nawia_diagnostics::{Diagnostic, Edit, Span};

/// The codes of all errors and warnings of this stage. Each one has an entry
/// in `docs/ERRORS.md`.
pub const CHECKER_CODES: &[&str] = &[
    UNKNOWN_NAME,
    UNKNOWN_TYPE,
    UNKNOWN_VARIANT,
    DECLARED_TWICE,
    SEVERAL_VARIANTS,
    HIDDEN,
    CANT_CHANGE,
    OUTSIDE_OF_LOOP,
    WRONG_MAIN,
    NOT_CONSTANT,
    CONTAINS_ITSELF,
    BAD_NUMBER,
    WRONG_TO_STRING,
    MISMATCH,
    UNDECIDED,
    OPERATOR,
    UNKNOWN_METHOD,
    UNKNOWN_FIELD,
    WRONG_COUNT,
    NOT_A_FUNCTION,
    TYPE_ARGUMENTS,
    FIELDS,
    UNUSED_RESULT,
    MIXED_QUESTION,
    FIELD_OVER_FUNCTION,
    PRINT_FUNCTION,
    COMPARE_FUNCTIONS,
    BAD_LOOP,
    NO_INDEX,
    BAD_KEY,
    ENDLESS,
    WRONG_ITEMS,
    NO_WAY_OUT,
    OTHER_ERROR,
    KEY_TWICE,
    NOT_ENTRIES,
    ENTRY_LITERAL,
    MISSING_CASES,
    PATTERN_TYPE,
    PATTERN_COUNT,
    NAMES_IN_PATTERN,
    UNUSED_VALUE,
    UNUSED_VARIABLE,
    NEVER_CHANGES,
    UNREACHABLE,
    USELESS_ARM,
];

const UNKNOWN_NAME: &str = "E0201";
const UNKNOWN_TYPE: &str = "E0202";
const UNKNOWN_VARIANT: &str = "E0203";
const DECLARED_TWICE: &str = "E0204";
const SEVERAL_VARIANTS: &str = "E0205";
const HIDDEN: &str = "E0206";
const CANT_CHANGE: &str = "E0207";
const OUTSIDE_OF_LOOP: &str = "E0208";
const WRONG_MAIN: &str = "E0209";
const NOT_CONSTANT: &str = "E0210";
const CONTAINS_ITSELF: &str = "E0211";
const BAD_NUMBER: &str = "E0212";
const WRONG_TO_STRING: &str = "E0213";
const MISMATCH: &str = "E0301";
const UNDECIDED: &str = "E0302";
const OPERATOR: &str = "E0303";
const UNKNOWN_METHOD: &str = "E0304";
const UNKNOWN_FIELD: &str = "E0305";
const WRONG_COUNT: &str = "E0306";
const NOT_A_FUNCTION: &str = "E0307";
const TYPE_ARGUMENTS: &str = "E0308";
const FIELDS: &str = "E0309";
const UNUSED_RESULT: &str = "E0310";
const MIXED_QUESTION: &str = "E0311";
const FIELD_OVER_FUNCTION: &str = "E0312";
const PRINT_FUNCTION: &str = "E0313";
const COMPARE_FUNCTIONS: &str = "E0314";
const BAD_LOOP: &str = "E0315";
const NO_INDEX: &str = "E0316";
const BAD_KEY: &str = "E0317";
const ENDLESS: &str = "E0318";
const WRONG_ITEMS: &str = "E0319";
const NO_WAY_OUT: &str = "E0320";
const OTHER_ERROR: &str = "E0321";
const KEY_TWICE: &str = "E0322";
const NOT_ENTRIES: &str = "E0323";
const ENTRY_LITERAL: &str = "E0324";
const MISSING_CASES: &str = "E0401";
const PATTERN_TYPE: &str = "E0402";
const PATTERN_COUNT: &str = "E0403";
const NAMES_IN_PATTERN: &str = "E0404";
const UNUSED_VALUE: &str = "W0001";
const UNUSED_VARIABLE: &str = "W0002";
const NEVER_CHANGES: &str = "W0003";
const UNREACHABLE: &str = "W0004";
const USELESS_ARM: &str = "W0005";

/// `1 value`, `2 values`
pub(crate) fn count(number: usize, what: &str) -> String {
    match number {
        0 => format!("no {what}s"),
        1 => format!("1 {what}"),
        _ => format!("{number} {what}s"),
    }
}

// Declarations.

pub(crate) fn unknown_type(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_TYPE,
        format!("there is no type called `{name}`"),
        span,
        "not a type",
    )
}

/// A variant where a type should be.
pub(crate) fn variant_as_type(span: Span, variant: &str, owner: &str) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_TYPE,
        format!("`{variant}` is not a type, but a variant of {owner}"),
        span,
        "a type should be here",
    )
    .with_fix(
        format!("write `{owner}`, and use `match` to find out which variant it is"),
        vec![Edit::new(span, owner)],
    )
}

/// A name that is already in use in the same place.
pub(crate) fn declared_twice(what: &str, name: &str, span: Span, first: Span) -> Diagnostic {
    Diagnostic::error(
        DECLARED_TWICE,
        format!("there are two {what} called `{name}`"),
        span,
        "this name is already taken",
    )
    .with_label(first, "the first one is here")
    .with_help("give one of them another name")
}

pub(crate) fn built_in_type(name: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        DECLARED_TWICE,
        format!("Nawia already has a type called `{name}`"),
        span,
        "this name is already taken",
    )
    .with_help("choose another name")
}

/// A struct that can never be built. Each step is a field: the name of the
/// struct in it, and the place where that is written.
pub(crate) fn contains_itself(name: &str, steps: &[(&str, Span)]) -> Diagnostic {
    let (last, span) = steps[steps.len() - 1];
    let mut error = Diagnostic::error(
        CONTAINS_ITSELF,
        format!("the struct `{name}` contains itself"),
        span,
        match steps.len() {
            1 => format!("each {name} needs another {name} here"),
            _ => format!("and this contains {last} again"),
        },
    );
    for &(inner, span) in &steps[..steps.len() - 1] {
        error = error.with_label(span, format!("this contains {inner}"));
    }
    error
        .with_explanation(
            "To build one, you would first need another one, and so on without an end.",
        )
        .with_fix(
            "use an `Option`, so that it can stop somewhere",
            vec![
                Edit::new(Span::at(span.start), "Option<"),
                Edit::new(Span::at(span.end), ">"),
            ],
        )
}

/// `Array` or `Int<String>`
pub(crate) fn type_arguments(
    name: &str,
    span: Span,
    wanted: usize,
    found: usize,
    is_built_in: bool,
) -> Diagnostic {
    let title = match (wanted, found) {
        (0, _) => format!("{name} takes no types in `< >`"),
        (_, 0) => format!("{name} needs to know what is in it"),
        _ => format!(
            "{name} takes {} in `< >`, but this has {found}",
            count(wanted, "type")
        ),
    };
    let label = match found < wanted {
        true => "something is missing here",
        false => "too many types",
    };
    let error = Diagnostic::error(TYPE_ARGUMENTS, title, span, label);
    // The `<...>` behind the name.
    let extra = Span::new((span.start + name.len()).min(span.end), span.end);
    let leave_out = vec![Edit::new(extra, "")];
    match (name, wanted) {
        (_, 0) if !is_built_in => error
            .with_explanation(
                "Only built-in types such as `Array<Int>` take other types in this version.",
            )
            .with_fix(format!("write only `{name}`"), leave_out),
        (_, 0) => error.with_fix(format!("write only `{name}`"), leave_out),
        ("Result", _) => error.with_help(
            "write the type of the value and the type of the error: `Result<Int, String>`",
        ),
        ("Map", _) => error
            .with_help("write the type of the keys and the type of the values: `Map<String, Int>`"),
        ("MapEntry", _) => error.with_help(
            "write the type of the key and the type of the value: `MapEntry<String, Int>`",
        ),
        _ => error.with_help(format!("write it like this: `{name}<Int>`")),
    }
}

/// `one` is the type that the keys would have: `a Float`.
pub(crate) fn bad_key(span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        BAD_KEY,
        "a map can't have keys of this type",
        span,
        format!("the keys would be {one}"),
    )
    .with_explanation(
        "The keys of a map are Strings, Ints or Bools. A map finds a key by comparing it \
         with the ones it has, and for these three types it is always clear when two are \
         the same.",
    )
    .with_help("a String works as a key for anything: `value.to_string()`")
}

/// `key` is the key as the program writes it.
pub(crate) fn key_twice(key: &str, span: Span, first: Span) -> Diagnostic {
    Diagnostic::error(
        KEY_TWICE,
        format!("the key `{key}` is in this map twice"),
        span,
        "this is the second one",
    )
    .with_label(first, "the first one is here")
    .with_explanation("A map has one value for each key, so the first value would be lost.")
    .with_help("leave one of them out")
}

/// `for (key, value) in` something that isn't the entries of a map. `span`
/// is the two names, and `what` says what the loop walks through.
pub(crate) fn not_entries(span: Span, value: Span, what: &str) -> Diagnostic {
    Diagnostic::error(
        NOT_ENTRIES,
        "`for (key, value)` works only on the entries of a map",
        span,
        "these two names stand for a key and its value",
    )
    .with_label(value, format!("this is {what}"))
}

/// `entry.key = ...` or `entry.value.push(...)`. `span` is the part that
/// would change.
pub(crate) fn entry_change(span: Span) -> Diagnostic {
    Diagnostic::error(
        ENTRY_LITERAL,
        "the parts of a `MapEntry` can't change",
        span,
        "this would change it",
    )
    .with_explanation(
        "A MapEntry is a copy of one key of a map with its value. Changing it would not \
         change the map.",
    )
    .with_help("change the map itself: `map[key] = value`")
}

pub(crate) fn entry_literal(span: Span) -> Diagnostic {
    Diagnostic::error(
        ENTRY_LITERAL,
        "a `MapEntry` can't be written out",
        span,
        "only `entries()` makes one",
    )
    .with_explanation("A MapEntry is one key of a map with its value.")
    .with_help("write a map and take its entries: `[key: value].entries()`")
}

// Names.

pub(crate) fn unknown_name(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_NAME,
        format!("there is nothing called `{name}` here"),
        span,
        "not a known name",
    )
}

/// A function uses a `var` that only the session around it has.
pub(crate) fn session_variable(error: Diagnostic, name: &str) -> Diagnostic {
    error
        .with_explanation(format!(
            "There is a `var` called `{name}`, but a function can't see variables outside of it. \
             It sees only what is declared with `let`."
        ))
        .with_help("give the function a parameter for it")
}

pub(crate) fn did_you_mean(error: Diagnostic, span: Span, name: &str) -> Diagnostic {
    let message = format!("did you mean `{name}`?");
    error.with_fix(message, vec![Edit::new(span, name)])
}

// Types of values.

/// A value of the wrong type.
pub(crate) fn mismatch(span: Span, found: &str, wanted: &str) -> Diagnostic {
    let error = Diagnostic::error(
        MISMATCH,
        format!("this should be {wanted}, but it is {found}"),
        span,
        format!("this is {found}"),
    );
    match found {
        "`()`" => error.with_explanation("`()` is what code gives that has nothing to return."),
        _ => error,
    }
}

/// A block without a value at its end. `end` is its closing brace.
pub(crate) fn ends_without_value(end: Span, wanted: &str) -> Diagnostic {
    Diagnostic::error(
        MISMATCH,
        format!("this block should give {wanted}, but it ends without a value"),
        end,
        "a value is missing before this",
    )
    .with_help("the last line of a block is its value. Write it without a `let` or an `=`")
}

pub(crate) fn endless_type(span: Span) -> Diagnostic {
    Diagnostic::error(
        ENDLESS,
        "the type of this would never end",
        span,
        "this would have to contain itself",
    )
    .with_explanation(
        "An array can't be one of its own items, and the same goes for other values. Such a \
         type would be `Array<Array<Array<...` without an end.",
    )
    .with_help("give the new value a variable of its own, with `let`")
}

fn unknown_part(span: Span, title: &str, label: &str, example: &str) -> Diagnostic {
    Diagnostic::error(UNDECIDED, title, span, label)
        .with_explanation("Nothing in the code around it decides that.")
        .with_help(format!(
            "write the type, for example like this: `{example}`"
        ))
}

/// `[]`
pub(crate) fn unknown_items(span: Span) -> Diagnostic {
    unknown_part(
        span,
        "what does this array hold?",
        "the type of its items is not clear",
        "let names: Array<String> = []",
    )
}

/// `[:]`
pub(crate) fn unknown_entries(span: Span) -> Diagnostic {
    unknown_part(
        span,
        "what does this map hold?",
        "the types of its keys and values are not clear",
        "let ages: Map<String, Int> = [:]",
    )
}

/// `None`
pub(crate) fn unknown_value(span: Span) -> Diagnostic {
    unknown_part(
        span,
        "what could be in this Option?",
        "the type of the missing value is not clear",
        "let winner: Option<String> = None",
    )
}

/// `Ok(1)`
pub(crate) fn unknown_error(span: Span) -> Diagnostic {
    unknown_part(
        span,
        "what is the error type of this Result?",
        "the type of a possible error is not clear",
        "let answer: Result<Int, String> = Ok(1)",
    )
}

/// `Err("no")`
pub(crate) fn unknown_ok(span: Span) -> Diagnostic {
    unknown_part(
        span,
        "what is the value type of this Result?",
        "the type of a good value is not clear",
        "let answer: Result<Int, String> = Err(\"no\")",
    )
}

pub(crate) fn unknown_other(span: Span) -> Diagnostic {
    unknown_part(
        span,
        "the type of this is not clear",
        "this could be anything",
        "let x: Int = ...",
    )
}

// Changes.

fn cant_change(span: Span, title: String) -> Diagnostic {
    Diagnostic::error(CANT_CHANGE, title, span, "this would change it")
}

pub(crate) fn change_of_let(name: &str, span: Span, declared: Span) -> Diagnostic {
    cant_change(
        span,
        format!("`{name}` can't change, because it was made with `let`"),
    )
    .with_label(declared, "it is declared here")
}

pub(crate) fn change_of_param(name: &str, span: Span, declared: Span) -> Diagnostic {
    cant_change(
        span,
        format!("`{name}` can't change, because it is a parameter"),
    )
    .with_label(declared, "it is declared here")
    .with_explanation("A function never changes the values of its caller.")
    .with_help(format!(
        "change a copy, and return it if the caller needs it: `var new_{name} = {name}`"
    ))
}

/// The same in an interactive session, where a `let` can be replaced.
pub(crate) fn change_of_session_let(name: &str, span: Span) -> Diagnostic {
    cant_change(
        span,
        format!("`{name}` can't change, because it was declared with `let`"),
    )
    .with_help(format!(
        "declare it again as a variable: `var {name} = ...`"
    ))
}

pub(crate) fn change_of_global(name: &str, span: Span) -> Diagnostic {
    cant_change(
        span,
        format!("`{name}` can't change, because it is declared outside of functions"),
    )
    .with_help("variables that change live inside of functions")
}

// Operators.

/// `types` is what the operator was used on.
pub(crate) fn operator(symbol: &str, span: Span, types: &str) -> Diagnostic {
    Diagnostic::error(
        OPERATOR,
        format!("`{symbol}` doesn't work on {types}"),
        span,
        "",
    )
}

pub(crate) fn compare_functions(span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        COMPARE_FUNCTIONS,
        "functions can't be compared",
        span,
        format!("this compares {one} with another"),
    )
    .with_explanation(
        "There is no way to find out whether two functions always do the same. So `==` and \
         `!=` work only on values without functions in them.",
    )
    .with_help(
        "compare something that tells them apart, such as a name or a number that you keep \
         next to each function",
    )
}

pub(crate) fn change_of_loop(name: &str, span: Span, declared: Span) -> Diagnostic {
    cant_change(
        span,
        format!("`{name}` can't change, because the loop gives it its value"),
    )
    .with_label(declared, "it is declared here")
    .with_help(format!(
        "to change it inside of the loop, use a copy: `var new_{name} = {name}`"
    ))
}

// Control flow.

pub(crate) fn if_without_else(keyword: Span, wanted: &str) -> Diagnostic {
    Diagnostic::error(
        MISMATCH,
        format!("this `if` should give {wanted}, but it has no `else`"),
        keyword,
        "what if the condition is false?",
    )
    .with_help("add an `else { ... }` with a value for that case")
}

/// `function` is the function that it is in, and how its result type is
/// written. `None` in a closure.
pub(crate) fn return_without_value(
    span: Span,
    wanted: &str,
    function: Option<(&str, &str)>,
) -> Diagnostic {
    let error = Diagnostic::error(
        MISMATCH,
        format!("this should return {wanted}, but it returns nothing"),
        span,
        "a value is missing here",
    );
    error.with_help(match function {
        Some((name, ty)) => format!(
            "write the value after `return`. If `{name}` should return nothing, remove the \
             `-> {ty}` from its first line"
        ),
        None => "write the value after `return`".to_string(),
    })
}

pub(crate) fn outside_of_loop(word: &str, span: Span, is_in_closure: bool) -> Diagnostic {
    let error = Diagnostic::error(
        OUTSIDE_OF_LOOP,
        format!("`{word}` works only in a loop"),
        span,
        "there is no loop around this",
    );
    match (is_in_closure, word) {
        (true, _) => error
            .with_explanation(
                "There is a loop further out, but a closure is a function of its own, and can't \
                 control the code that calls it.",
            )
            .with_help(
                "`return` ends this call of the closure. To stop early, use a `for` loop \
                 instead of the closure",
            ),
        (false, "break") => error.with_help("to leave the function, write `return`"),
        _ => error.with_help("leave it out. To leave the function, write `return`"),
    }
}

pub(crate) fn bad_loop(span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        BAD_LOOP,
        "a `for` loop can't walk through this",
        span,
        format!("this is {one}"),
    )
    .with_explanation("A `for` loop walks through an array or a range such as `0..10`.")
}

// Calls.

/// `missing` says what the parameters without a value are, if that is known.
pub(crate) fn wrong_count(
    name: &str,
    span: Span,
    wanted: usize,
    found: usize,
    missing: &[String],
) -> Diagnostic {
    let title = match found {
        0 => format!("{name} takes {}, but gets none", count(wanted, "value")),
        _ => format!("{name} takes {}, but gets {found}", count(wanted, "value")),
    };
    let label = match (missing, found > wanted) {
        (_, true) if found - wanted == 1 => "this one is too much".to_string(),
        (_, true) => "these are too much".to_string(),
        ([], false) => "something is missing here".to_string(),
        (missing, false) => format!("missing: {}", missing.join(" and ")),
    };
    let error = Diagnostic::error(WRONG_COUNT, title, span, label);
    // `Empty(1)` for a variant that holds nothing.
    let is_variant = name
        .trim_matches('`')
        .starts_with(|c: char| c.is_ascii_uppercase());
    match (missing, found > wanted) {
        (_, true) if wanted == 0 && is_variant => error.with_help(format!("write only {name}")),
        (_, true) if found - wanted == 1 => error.with_help("leave it out"),
        (_, true) => error.with_help("leave them out"),
        ([], false) => error,
        // A parameter with a name is shown as `name` (a Type).
        ([first, ..], false) if first.starts_with('`') => {
            error.with_help(format!("add a value for {}", missing.join(" and for ")))
        }
        (missing, false) => error.with_help(format!("add {}", missing.join(" and "))),
    }
}

pub(crate) fn not_a_function(span: Span, one: &str) -> Diagnostic {
    let error = Diagnostic::error(
        NOT_A_FUNCTION,
        format!("this can't be called, because it is {one}"),
        span,
        "this is not a function",
    );
    match one {
        // `2(x + 1)` is how maths writes a product.
        "an Int" | "a Float" => error.with_help(
            "to multiply, write a `*` in front of the `(`. To use only the value, leave out \
             the `( )` and what is in them",
        ),
        _ => error.with_help("to use the value, leave out the `( )` and what is in them"),
    }
}

// Structs and arrays.

/// `a`, `a and b`, `a, b and c`
pub(crate) fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [start @ .., last] => format!("{} and {last}", start.join(", ")),
    }
}

pub(crate) fn unknown_field(of: &str, name: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_FIELD,
        format!("{of} has no field called `{name}`"),
        span,
        format!("not a field of {of}"),
    )
}

pub(crate) fn field_twice(name: &str, span: Span, first: Span) -> Diagnostic {
    Diagnostic::error(
        FIELDS,
        format!("the field `{name}` gets a value twice"),
        span,
        "this is the second one",
    )
    .with_label(first, "the first one is here")
    .with_help("leave one of them out")
}

pub(crate) fn missing_fields(of: &str, span: Span, missing: &[&str]) -> Diagnostic {
    let names: Vec<String> = missing.iter().map(|name| format!("`{name}`")).collect();
    let (title, label) = match missing.len() {
        1 => ("a field", "has"),
        _ => ("some fields", "have"),
    };
    let names = listed(&names);
    Diagnostic::error(
        FIELDS,
        format!("{title} of this {of} {label} no value"),
        span,
        format!("missing: {names}"),
    )
    .with_explanation("Every field needs a value. If one can be missing, make it an `Option`.")
    .with_help(format!(
        "add {} between the braces",
        listed(
            &(missing.iter())
                .map(|name| format!("`{name}: ...`"))
                .collect::<Vec<_>>()
        )
    ))
}

pub(crate) fn not_a_struct(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        FIELDS,
        format!("{name} is an enum, so it has no fields"),
        span,
        "only structs are built like this",
    )
    .with_help("write one of its variants, with its values in `( )` if it has any")
}

pub(crate) fn no_index(span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        NO_INDEX,
        format!("{one} has no items to pick with `[ ]`"),
        span,
        format!("this is {one}"),
    )
}

// Variants.

pub(crate) fn unknown_variant(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_VARIANT,
        format!("there is no variant called `{name}`"),
        span,
        "no enum has this variant",
    )
}

pub(crate) fn no_such_variant(span: Span, name: &str, of: &str) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_VARIANT,
        format!("{of} has no variant called `{name}`"),
        span,
        format!("not a variant of {of}"),
    )
}

/// `Point` without fields, or `Shape` without a variant.
pub(crate) fn type_as_value(span: Span, name: &str, what: &str) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_VARIANT,
        format!("`{name}` is not a value, but the name of a type"),
        span,
        format!("this is the {what} itself"),
    )
}

/// `Point.Circle`
pub(crate) fn struct_has_no_variants(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_VARIANT,
        format!("{name} is a struct, so it has no variants"),
        span,
        "only enums have variants",
    )
    .with_help(format!(
        "to build a {name}, write `{name} {{ ... }}` with a value for each field"
    ))
}

pub(crate) fn several_variants(span: Span, name: &str, number: usize) -> Diagnostic {
    Diagnostic::error(
        SEVERAL_VARIANTS,
        format!("there are {number} variants called `{name}`"),
        span,
        "which one is meant?",
    )
}

/// `None()`
pub(crate) fn empty_variant(name: &str, parentheses: Span) -> Diagnostic {
    Diagnostic::error(
        WRONG_COUNT,
        format!("`{name}` holds nothing, so it has no `( )`"),
        parentheses,
        "not needed",
    )
    .with_fix("leave them out", vec![Edit::new(parentheses, "")])
}

// Methods.

/// A function that a built-in method always hides after a dot.
pub(crate) fn hidden(name: &str, span: Span, ty: &str) -> Diagnostic {
    Diagnostic::error(
        HIDDEN,
        format!("{ty} already has a method called `{name}`"),
        span,
        "this name is already taken",
    )
    .with_explanation(format!(
        "`value.{name}()` would always call the method, and never this function.",
    ))
    .with_help(match name {
        "to_string" => "only your own structs and enums can have their own `to_string`",
        _ => "give the function another name",
    })
}

/// `ty` is the struct or enum that it is for. `None` if it takes nothing.
pub(crate) fn wrong_to_string(span: Span, ty: Option<&str>) -> Diagnostic {
    let ty = ty.unwrap_or("YourType");
    Diagnostic::error(
        WRONG_TO_STRING,
        "`to_string` has to take one value and return a String",
        span,
        "this doesn't fit",
    )
    .with_explanation(
        "It says how a struct or enum looks as text. `print` and `{ }` in strings use it too, so \
         it always has the same form.",
    )
    .with_help(format!(
        "write it like this, or give the function another name: `fn to_string(value: {ty}) -> \
         String`"
    ))
}

pub(crate) fn two_to_strings(span: Span, ty: &str, first: Span) -> Diagnostic {
    Diagnostic::error(
        DECLARED_TWICE,
        format!("there are two `to_string` functions for {ty}"),
        span,
        "this is the second one",
    )
    .with_label(first, "the first one is here")
    .with_explanation("Each type can have only one, or `print` wouldn't know which to use.")
    .with_help("keep one, and give the other another name")
}

pub(crate) fn which_to_string(span: Span) -> Diagnostic {
    Diagnostic::error(
        UNDECIDED,
        "which `to_string` is this?",
        span,
        "several types have their own",
    )
    .with_help("write a closure with the type: `fn(value: YourType) { value.to_string() }`")
}

pub(crate) fn unknown_method(of: &str, name: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_METHOD,
        format!("{of} has no method called `{name}`"),
        span,
        format!("not a method of {of}"),
    )
}

/// `length(xs)`
pub(crate) fn method_as_function(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_NAME,
        format!("`{name}` is a method, so it comes after a dot"),
        span,
        "a method can't be called like this",
    )
}

pub(crate) fn field_not_callable(name: &str, span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        NOT_A_FUNCTION,
        format!("the field `{name}` can't be called, because it holds {one}"),
        span,
        "this is not a function",
    )
}

/// A field and a function have the same name, and the function was meant.
pub(crate) fn field_over_function(
    name: &str,
    span: Span,
    of: &str,
    one: &str,
    holds_function: bool,
) -> Diagnostic {
    let title = match holds_function {
        false => format!("the field `{name}` can't be called, because it holds {one}"),
        true => format!("the function in the field `{name}` takes other values"),
    };
    let label = match holds_function {
        false => format!("this is the field `{name}` of {of}"),
        true => format!("this field holds {one}"),
    };
    Diagnostic::error(FIELD_OVER_FUNCTION, title, span, label).with_explanation(format!(
        "There is also a function called `{name}`. After a dot, fields come before functions, \
         so the function was not used."
    ))
}

/// `f().push(1)`
pub(crate) fn change_of_nothing(method: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        CANT_CHANGE,
        format!("`{method}` changes an array, but this one is not in a variable"),
        span,
        "the change would be lost",
    )
    .with_help("store it in a `var` first")
}

pub(crate) fn print_function(span: Span, one: &str, is_function: bool) -> Diagnostic {
    let error = Diagnostic::error(
        PRINT_FUNCTION,
        "a function can't be printed",
        span,
        format!("this is {one}"),
    );
    match is_function {
        true => error.with_help("did you want to call it? Then add `( )`"),
        false => error.with_explanation("There is a function somewhere inside of this value."),
    }
}

/// A method that doesn't work on what is in an array, or a function that
/// doesn't work on its values.
pub(crate) fn wrong_items(name: &str, span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        WRONG_ITEMS,
        format!("`{name}` doesn't work on {one}"),
        span,
        format!("this is used on {one}"),
    )
}

// Closures.

pub(crate) fn closure_count(span: Span, wanted: usize, found: usize) -> Diagnostic {
    let found = match found {
        0 => "none".to_string(),
        _ => found.to_string(),
    };
    Diagnostic::error(
        WRONG_COUNT,
        format!(
            "this closure should take {}, but it takes {found}",
            count(wanted, "value")
        ),
        span,
        "these are its parameters",
    )
    .with_help(format!(
        "write it with {}, as in `fn({}) {{ ... }}`",
        count(wanted, "parameter"),
        match wanted {
            0 => "",
            1 => "x",
            2 => "a, b",
            _ => "a, b, ...",
        }
    ))
}

pub(crate) fn untyped_param(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        UNDECIDED,
        format!("what is the type of `{name}`?"),
        span,
        "nothing decides its type",
    )
    .with_explanation(
        "A closure can leave out the types of its parameters only where its place says what they \
         are, as in `names.each(fn(name) { ... })`.",
    )
    .with_help(format!(
        "write the type, for example like this: `{name}: Int`"
    ))
}

pub(crate) fn closure_calls_itself(span: Span, name: &str) -> Diagnostic {
    Diagnostic::error(
        UNKNOWN_NAME,
        format!("there is nothing called `{name}` here yet"),
        span,
        "the closure is not finished at this point",
    )
    .with_explanation("A variable exists only after its value. So a closure can't use itself.")
    .with_help(format!(
        "write a function instead: `fn {name}(...) {{ ... }}`"
    ))
}

// Patterns.

pub(crate) fn change_of_pattern(name: &str, span: Span, declared: Span) -> Diagnostic {
    cant_change(
        span,
        format!("`{name}` can't change, because it comes from a pattern"),
    )
    .with_label(declared, "it is declared here")
    .with_help(format!("use a copy: `var new_{name} = {name}`"))
}

pub(crate) fn pattern_type(span: Span, of_pattern: &str, of_value: &str) -> Diagnostic {
    Diagnostic::error(
        PATTERN_TYPE,
        format!("this pattern is for {of_pattern}, but the value is {of_value}"),
        span,
        "this can never fit",
    )
}

pub(crate) fn variant_of_other(span: Span, name: &str, other: &str, of_value: &str) -> Diagnostic {
    Diagnostic::error(
        PATTERN_TYPE,
        format!("`{name}` is a variant of {other}, but the value is {of_value}"),
        span,
        "this can never fit",
    )
}

pub(crate) fn wrong_pattern_count(
    name: &str,
    span: Span,
    wanted: usize,
    found: usize,
) -> Diagnostic {
    let found_text = match found {
        0 => "none".to_string(),
        _ => found.to_string(),
    };
    let error = Diagnostic::error(
        PATTERN_COUNT,
        format!(
            "`{name}` holds {}, but the pattern has {found_text}",
            count(wanted, "value")
        ),
        span,
        match found < wanted {
            true => "something is missing here",
            false => "there are too many here",
        },
    );
    match (wanted, found) {
        // The caller has a fix for a pattern without any values.
        (_, 0) => error,
        (0, _) => error.with_help(format!("write only `{name}`")),
        _ => error.with_help(format!(
            "write one pattern for each value. A `_` stands for a value that isn't needed: \
             `{name}({})`",
            vec!["_"; wanted].join(", ")
        )),
    }
}

pub(crate) fn name_twice_in_pattern(name: &str, span: Span, first: Span) -> Diagnostic {
    Diagnostic::error(
        NAMES_IN_PATTERN,
        format!("the name `{name}` is in this pattern twice"),
        span,
        "this is the second one",
    )
    .with_label(first, "the first one is here")
    .with_explanation("A name in a pattern is a new variable, and not a comparison.")
    .with_help(
        "to ask whether two parts are equal, give them two names and add a condition: \
         `Pair(a, b) if a == b => ...`",
    )
}

/// `A(x) | B`
pub(crate) fn not_on_both_sides(name: &str, span: Span, other: Span) -> Diagnostic {
    Diagnostic::error(
        NAMES_IN_PATTERN,
        format!("`{name}` is only on one side of the `|`"),
        span,
        "it is here",
    )
    .with_label(other, "but not here")
    .with_explanation(
        "The code after the `=>` runs for both sides, so both have to give it the same names.",
    )
    .with_help("write `_` if the value isn't needed, or make two arms out of this one")
}

pub(crate) fn other_type_on_other_side(name: &str, span: Span, here: &str) -> Diagnostic {
    Diagnostic::error(
        NAMES_IN_PATTERN,
        format!("`{name}` has different types on the two sides of the `|`"),
        span,
        format!("here it is {here}"),
    )
    .with_help("make two arms out of this one")
}

pub(crate) fn field_twice_in_pattern(name: &str, span: Span, first: Span) -> Diagnostic {
    Diagnostic::error(
        FIELDS,
        format!("the field `{name}` is in this pattern twice"),
        span,
        "this is the second one",
    )
    .with_label(first, "the first one is here")
    .with_help("leave one of them out")
}

pub(crate) fn missing_in_pattern(span: Span, missing: &[&str]) -> Diagnostic {
    let names: Vec<String> = missing.iter().map(|name| format!("`{name}`")).collect();
    let names = listed(&names);
    Diagnostic::error(
        FIELDS,
        format!("this pattern says nothing about {names}"),
        span,
        "some fields are missing",
    )
}

// The `?` operator.

pub(crate) fn mixed_question(span: Span, found: &str, result: &str) -> Diagnostic {
    Diagnostic::error(
        MIXED_QUESTION,
        format!("this `?` is on {found}, but the result has to be {result}"),
        span,
        "this can't return early from here",
    )
}

pub(crate) fn no_way_out(span: Span, found: &str, result: &str) -> Diagnostic {
    let kind = match found.contains("Option") {
        true => "`None`",
        false => "the error",
    };
    Diagnostic::error(
        NO_WAY_OUT,
        format!("`?` can't return {kind}, because the result has to be {result}"),
        span,
        format!("this is on {found}"),
    )
}

pub(crate) fn question_on_other(span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        NO_WAY_OUT,
        format!("`?` doesn't work on {one}"),
        span,
        "not needed here",
    )
    .with_explanation(
        "`?` gets the value out of an Option or a Result. If there is none, it returns from the \
         function.",
    )
    .with_fix("leave it out", vec![Edit::new(span, "")])
}

pub(crate) fn other_error(span: Span, found: &str, wanted: &str) -> Diagnostic {
    Diagnostic::error(
        OTHER_ERROR,
        format!("this `?` would return {found} as the error, but it has to be {wanted}"),
        span,
        format!("the error here is {found}"),
    )
}

// What a `match` covers.

/// `is_open` means that the cases are examples, because there are more values
/// than anyone can list.
pub(crate) fn missing_cases(span: Span, cases: &[String], is_open: bool) -> Diagnostic {
    let shown = match cases {
        [a, b, c, rest @ ..] if rest.len() > 1 => {
            format!("{a}, {b}, {c} and {} more cases", rest.len())
        }
        cases => listed(cases),
    };
    let title = match (is_open, cases) {
        (_, [only]) if only == "`_`" => "this `match` doesn't cover every value".to_string(),
        (true, _) => format!("this `match` doesn't cover every value, for example {shown}"),
        (false, _) => format!("this `match` doesn't cover {shown}"),
    };
    let label = match cases.len() {
        1 => "what should happen in this case?",
        _ => "what should happen in these cases?",
    };
    Diagnostic::error(MISSING_CASES, title, span, label)
}

pub(crate) fn too_many_cases(span: Span) -> Diagnostic {
    Diagnostic::error(
        MISSING_CASES,
        "this `match` is too complicated to check",
        span,
        "there are too many combinations in here",
    )
    .with_help("split it into several smaller ones, or add an arm for `_` in more places")
}

/// `is_whole` is false if only one side of a `|` is useless.
pub(crate) fn useless_arm(span: Span, is_whole: bool, is_empty: bool) -> Diagnostic {
    let title = match is_whole {
        true => "this arm can never run",
        false => "this side of the `|` can never fit",
    };
    let warning = Diagnostic::warning(
        USELESS_ARM,
        title,
        span,
        match is_empty {
            true => "there is no number in this range",
            false => "the patterns before it cover this already",
        },
    );
    match (is_empty, is_whole) {
        (true, _) => warning
            .with_explanation("A range with `..` stops before its last number.")
            .with_help("to include the last number, write `..=`"),
        // The caller may know more about why.
        (false, _) => warning,
    }
}

// Values that nobody uses.

pub(crate) fn unused_result(span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        UNUSED_RESULT,
        "nobody looks at this Result",
        span,
        format!("this is {one}"),
    )
    .with_explanation("If it is an `Err`, the program would go on as if nothing had happened.")
}

pub(crate) fn unused_option(span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        UNUSED_RESULT,
        "nobody looks at this Option",
        span,
        format!("this is {one}"),
    )
    .with_explanation("If it is `None`, the program would go on as if nothing had happened.")
}

pub(crate) fn unused_value(span: Span, one: &str) -> Diagnostic {
    Diagnostic::warning(
        UNUSED_VALUE,
        "this value is never used",
        span,
        format!("this is {one}, and it goes nowhere"),
    )
}

// Variables and code that nobody uses.

pub(crate) fn unused_variable(what: &str, name: &str, span: Span, is_changed: bool) -> Diagnostic {
    match is_changed {
        true => Diagnostic::warning(
            UNUSED_VARIABLE,
            format!("`{name}` gets new values, but nothing reads them"),
            span,
            "this variable is never used",
        ),
        false => Diagnostic::warning(
            UNUSED_VARIABLE,
            format!("the {what} `{name}` is never used"),
            span,
            "nothing reads this",
        ),
    }
}

pub(crate) fn never_changes(name: &str, span: Span, keyword: Span) -> Diagnostic {
    Diagnostic::warning(
        NEVER_CHANGES,
        format!("`{name}` never changes"),
        span,
        "this keeps its first value",
    )
    .with_fix(
        "`let` says so to everyone who reads this",
        vec![Edit::new(keyword, "let")],
    )
}

pub(crate) fn unreachable(span: Span, end: Span, why: &str) -> Diagnostic {
    Diagnostic::warning(
        UNREACHABLE,
        "this code can never run",
        span,
        "the program never gets here",
    )
    .with_label(end, why)
    .with_help(match why.contains("loop") {
        true => "remove this code, or give the loop a `break`",
        false => "remove this code, or move it to a place where it can run",
    })
}

// Constants.

pub(crate) fn not_constant(what: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        NOT_CONSTANT,
        format!("{what} can't be in a constant"),
        span,
        "this has to be a fixed value",
    )
    .with_explanation(
        "A `let` outside of functions is a constant. It can have fixed values, operators on them, \
         and other constants.",
    )
    .with_help("move the `let` into the function that needs it, or write a function")
}

/// Each step is a constant, and where the one before it uses it.
pub(crate) fn constant_circle(steps: &[(&str, Span)]) -> Diagnostic {
    let (name, span) = steps[steps.len() - 1];
    let mut error = Diagnostic::error(
        NOT_CONSTANT,
        format!("the constant `{name}` needs its own value"),
        span,
        match steps.len() {
            1 => format!("this is `{name}` again"),
            _ => format!("and this needs `{name}` again"),
        },
    );
    for &(inner, span) in &steps[..steps.len() - 1] {
        error = error.with_label(span, format!("this needs `{inner}`"));
    }
    error
        .with_explanation("To work it out, you would first need to know it.")
        .with_help("write a fixed value for one of them")
}

pub(crate) fn constant_by_zero(span: Span) -> Diagnostic {
    Diagnostic::error(
        BAD_NUMBER,
        "this constant divides by zero",
        span,
        "there is no such number",
    )
    .with_help("divide by a number that is not zero")
}

pub(crate) fn constant_too_big(span: Span) -> Diagnostic {
    Diagnostic::error(
        BAD_NUMBER,
        "this number doesn't fit into an Int",
        span,
        "the result is too far from zero",
    )
    .with_explanation(format!(
        "An Int holds whole numbers from {} to {}.",
        i64::MIN,
        i64::MAX
    ))
    .with_help("a Float can hold bigger numbers, but not all of them exactly")
}

// `main`.

pub(crate) fn main_params(span: Span) -> Diagnostic {
    Diagnostic::error(
        WRONG_MAIN,
        "`main` takes no parameters",
        span,
        "nothing can fill these in",
    )
    .with_explanation("The program starts with `main`, so no other code calls it with values.")
    .with_help("use a `let` inside of `main`")
}

pub(crate) fn main_result(span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        WRONG_MAIN,
        format!("`main` can't return {one}"),
        span,
        "nothing would use this",
    )
    .with_explanation(
        "`main` returns nothing, or a `Result<Unit, E>`. With an `Err`, the program prints the \
         error and fails.",
    )
}

pub(crate) fn main_error(span: Span, one: &str) -> Diagnostic {
    Diagnostic::error(
        WRONG_MAIN,
        format!("`main` can't have {one} as its error"),
        span,
        "the program can't print this",
    )
    .with_explanation("If `main` returns an `Err`, the program prints the error in it.")
    .with_help("use a String or an enum without functions in it")
}

/// `span` is the end of the program.
pub(crate) fn no_main(span: Span) -> Diagnostic {
    Diagnostic::error(
        WRONG_MAIN,
        "this program has no `main`",
        span,
        "the file ends here without one",
    )
    .with_explanation("`main` is the function that the program starts with.")
}

pub(crate) fn did_you_mean_main(error: Diagnostic, span: Span, name: &str) -> Diagnostic {
    error.with_fix(
        format!("did you mean `{name}`?"),
        vec![Edit::new(span, "main")],
    )
}
