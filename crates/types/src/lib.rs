//! Name resolution and type checking. Turns a syntax tree into a typed tree.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "the checker is not complete yet")
)]
#![cfg_attr(test, allow(dead_code))]

mod body;
mod declarations;
mod errors;
mod infer;
mod reports;
mod similar;
pub mod tree;
mod types;

use nawia_diagnostics::Diagnostic;
use nawia_syntax::Parsed;
use nawia_syntax::ast::ItemKind;

use body::Body;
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
    let globals = Globals::collect(source, parsed, &mut reports);
    let mut functions = Vec::new();
    for item in &parsed.program.items {
        if let ItemKind::Function(item) = &item.kind {
            let id = FunctionId(functions.len());
            let (function, after) = Body::new(&globals, source, reports).function(id, item);
            functions.push(function);
            reports = after;
        }
    }
    let mut diagnostics = parsed.diagnostics.clone();
    diagnostics.append(&mut reports.list);
    diagnostics.sort_by_key(|diagnostic| diagnostic.main.span.start);
    Checked { diagnostics }
}
