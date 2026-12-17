//! Name resolution and type checking. Turns a syntax tree into a typed tree.

mod declarations;
mod errors;
mod reports;
mod similar;
pub mod tree;
mod types;

use nawia_diagnostics::Diagnostic;
use nawia_syntax::Parsed;

use declarations::Globals;
pub use errors::CHECKER_CODES;
use reports::Reports;
pub use types::{ConstantId, EnumId, FunctionId, LocalId, StructId, Type, UnknownId};

/// What the checker found in a program.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// What is wrong, in the order of the file. It includes the mistakes that
    /// the parser found.
    pub diagnostics: Vec<Diagnostic>,
}

/// Checks a program. `parsed` is the tree of `source`.
pub fn check(source: &str, parsed: &Parsed) -> Checked {
    let mut reports = Reports::default();
    Globals::collect(source, parsed, &mut reports);
    let mut diagnostics = parsed.diagnostics.clone();
    diagnostics.append(&mut reports.list);
    diagnostics.sort_by_key(|diagnostic| diagnostic.main.span.start);
    Checked { diagnostics }
}
