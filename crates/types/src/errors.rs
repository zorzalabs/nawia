//! The words for everything that the checker can find.

use nawia_diagnostics::{Diagnostic, Edit, Span};

/// The codes of all errors and warnings of this stage. Each one has an entry
/// in `docs/ERRORS.md`.
pub const CHECKER_CODES: &[&str] = &[
    UNKNOWN_TYPE,
    DECLARED_TWICE,
    CONTAINS_ITSELF,
    TYPE_ARGUMENTS,
    NO_MAPS,
];

const UNKNOWN_TYPE: &str = "E0202";
const DECLARED_TWICE: &str = "E0204";
const CONTAINS_ITSELF: &str = "E0211";
const TYPE_ARGUMENTS: &str = "E0308";
const NO_MAPS: &str = "E0317";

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
    match (name, wanted) {
        (_, 0) if !is_built_in => error.with_explanation(
            "Only built-in types such as `Array<Int>` take other types in this version.",
        ),
        (_, 0) => error,
        ("Result", _) => error.with_help(
            "write the type of the value and the type of the error: `Result<Int, String>`",
        ),
        _ => error.with_help(format!("write it like this: `{name}<Int>`")),
    }
}

pub(crate) fn no_maps(span: Span) -> Diagnostic {
    Diagnostic::error(NO_MAPS, "maps don't work yet", span, "this needs a map")
        .with_explanation(
            "They are part of the language, but this version of the compiler can't build them.",
        )
        .with_help("until then, an array of structs with a key and a value can do the job")
}
