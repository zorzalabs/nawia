//! Name resolution and type checking. Turns a syntax tree into a typed tree.

mod body;
mod built_in;
mod constants;
mod declarations;
mod entry;
mod errors;
mod exhaustive;
mod infer;
pub mod notes;
mod reports;
mod session;
pub mod tree;
mod types;

use nawia_diagnostics::{Diagnostic, Severity};
use nawia_syntax::Parsed;
use nawia_syntax::ast::{self, ItemKind};

use body::Body;
pub use built_in::{BuiltIn, METHODS, Method, MethodInfo, NAMES, NameInfo};
use constants::Numbers;
use declarations::Globals;
pub use errors::CHECKER_CODES;
use notes::{Analysis, Notes};
use reports::Reports;
pub use session::{Added, Code, Session};
use tree::{Constant, Expr, Program};
pub use types::{ConstantId, EnumId, FunctionId, LocalId, StructId, Type, UnknownId};

/// What the checker found in a program.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// What is wrong, in the order of the file. It includes the mistakes that
    /// the parser found.
    pub diagnostics: Vec<Diagnostic>,
    /// The program, if there are no errors.
    pub program: Option<Program>,
}

/// What to look for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Whether to report values that nobody uses. A REPL prints them instead.
    pub unused_values: bool,
    /// Whether the program needs a `main`.
    pub needs_main: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            unused_values: true,
            needs_main: true,
        }
    }
}

/// Checks a program. `parsed` is the tree of `source`.
pub fn check(source: &str, parsed: &Parsed, options: Options) -> Checked {
    let work = work(source, parsed, options, Reports::default());
    let (diagnostics, has_errors) = join(parsed.diagnostics.clone(), work.reports);
    let globals = work.globals;
    let constants = (globals.constants.into_iter().zip(work.values)).map(|(info, value)| {
        Some(Constant {
            name: info.name,
            span: info.span,
            value: value?,
        })
    });
    let program = match has_errors {
        true => None,
        // Without errors, every constant has a value.
        false => constants.collect::<Option<_>>().map(|constants| Program {
            structs: globals.structs,
            enums: globals.enums,
            functions: work.functions,
            constants,
            constant_order: work.order,
            main: work.main,
        }),
    };
    Checked {
        diagnostics,
        program,
    }
}

/// Checks a program for an editor. The messages are those of [`check`]. On
/// top of them come notes about what each name stands for, which are there
/// for a broken program too. If the source has a
/// [`CURSOR`](notes::CURSOR), the notes also say what can be written there.
pub fn analyze(source: &str, parsed: &Parsed, options: Options) -> Analysis {
    let mut reports = Reports::default();
    reports.notes = Some(Notes::default());
    let mut work = work(source, parsed, options, reports);
    let notes = work.reports.notes.take().unwrap_or_default();
    let (diagnostics, _) = join(parsed.diagnostics.clone(), work.reports);
    Analysis::new(diagnostics, notes, work.globals)
}

/// What the checker has when it is done with a program.
struct Work {
    globals: Globals,
    reports: Reports,
    functions: Vec<tree::Function>,
    /// The value of each constant that could be checked.
    values: Vec<Option<Expr>>,
    order: Vec<ConstantId>,
    main: Option<FunctionId>,
}

fn work(source: &str, parsed: &Parsed, options: Options, mut reports: Reports) -> Work {
    let mut globals = Globals::new();
    let found = &parsed.diagnostics;
    globals.collect(source, &parsed.program, found, &mut reports);
    let items: Vec<&ast::Constant> = (parsed.program.items.iter())
        .filter_map(|item| match &item.kind {
            ItemKind::Constant(item) => Some(item),
            _ => None,
        })
        .collect();
    let mut numbers = Numbers(vec![None; items.len()]);
    let order = constants::order(&globals, &items, &mut reports);
    let mut values: Vec<Option<Expr>> = vec![None; items.len()];
    for &id in &order {
        let body = Body::new(&globals, source, options, reports);
        let (value, after) = body.constant(id, items[id.0]);
        reports = after;
        numbers.0[id.0] = numbers.work_out(&value, &mut reports);
        let info = &mut globals.constants[id.0];
        if info.ty_span.is_none() {
            info.ty = value.ty.clone();
        }
        values[id.0] = Some(value);
    }
    let mut functions = Vec::new();
    for item in &parsed.program.items {
        if let ItemKind::Function(item) = &item.kind {
            let id = FunctionId(functions.len());
            let (function, after) =
                Body::new(&globals, source, options, reports).function(id, item);
            functions.push(function);
            reports = after;
        }
    }
    let main = entry::check_main(&globals, &mut reports);
    let has_errors = !parsed.diagnostics.is_empty() || reports.count > 0;
    if options.needs_main && main.is_none() && !has_errors {
        entry::report_missing(&globals, source, &mut reports);
    }
    Work {
        globals,
        reports,
        functions,
        values,
        order,
        main,
    }
}

/// All messages in the order of the file, and whether there are errors.
fn join(mut diagnostics: Vec<Diagnostic>, mut reports: Reports) -> (Vec<Diagnostic>, bool) {
    diagnostics.append(&mut reports.list);
    // Warnings are not urgent while there are errors, and a broken program
    // gives wrong ones.
    let is_error = |diagnostic: &Diagnostic| diagnostic.severity == Severity::Error;
    let has_errors = diagnostics.iter().any(is_error);
    if has_errors {
        diagnostics.retain(is_error);
    }
    diagnostics.sort_by_key(|diagnostic| diagnostic.main.span.start);
    (diagnostics, has_errors)
}
