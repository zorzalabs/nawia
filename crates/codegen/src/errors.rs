//! The words for everything that can't be compiled.

use nawia_diagnostics::{Diagnostic, Span};

/// The codes of all errors of this stage. Each one has an entry in
/// `docs/ERRORS.md`.
pub const CODEGEN_CODES: &[&str] = &[NOT_YET];

const NOT_YET: &str = "E0501";

/// The program uses `what`, at the first of these places with their labels.
pub(crate) fn not_yet(what: &str, places: &[(Span, String)], help: &str) -> Diagnostic {
    let (first, label) = &places[0];
    let title = format!("{what} can't be compiled to WebAssembly yet");
    let error = Diagnostic::error(NOT_YET, title, *first, label.as_str())
        .with_explanation("Nothing is wrong with the program. This part of Nawia is still missing.")
        .with_help(help);
    (places[1..].iter()).fold(error, |error, (span, label)| {
        error.with_label(*span, label.as_str())
    })
}
