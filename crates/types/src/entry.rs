//! `main`, where a program starts.

use nawia_diagnostics::Span;

use crate::declarations::Globals;
use crate::reports::Reports;
use crate::{FunctionId, Type, errors};
use nawia_diagnostics::similar;

/// Checks that the program can start with `main`, if there is one.
pub(crate) fn check_main(globals: &Globals, reports: &mut Reports) -> Option<FunctionId> {
    let id = globals.function_called("main")?;
    let main = &globals.functions[id.0];
    if let (Some(first), Some(last)) = (main.params.first(), main.params.last()) {
        reports.add(errors::main_params(first.span.to(last.ty_span)));
    }
    let Some(span) = main.result_span else {
        return Some(id);
    };
    match &main.result {
        Type::Unit | Type::Error => {}
        Type::Result(value, error) if !matches!(**value, Type::Unit | Type::Error) => {
            let better = format!("Result<Unit, {}>", globals.show(error));
            reports.add(
                errors::main_result(span, &globals.one(&main.result))
                    .with_help(format!("write `{better}`, and end `main` with `Ok(())`")),
            );
        }
        Type::Result(_, error) => {
            if !globals.can_print(error) {
                reports.add(errors::main_error(span, &globals.one(error)));
            }
        }
        result => reports.add(
            errors::main_result(span, &globals.one(result))
                .with_help("leave the result type out, and `print` what the reader should see"),
        ),
    }
    Some(id)
}

/// Reports that there is no `main`.
pub(crate) fn report_missing(globals: &Globals, source: &str, reports: &mut Reports) {
    let end = Span::at(source.trim_end().len());
    let error = errors::no_main(end);
    if globals.is_constant("main") {
        return reports
            .add(error.with_help("`main` is a constant here, but it has to be a function"));
    }
    let names = globals
        .functions
        .iter()
        .map(|function| function.name.as_str());
    let other = similar("main", names);
    let span = other
        .and_then(|name| globals.function_called(name))
        .map(|id| globals.functions[id.0].span);
    reports.add(match (other, span) {
        (Some(other), Some(span)) => errors::did_you_mean_main(error, span, other),
        _ => error.with_help("add a function: `fn main() { ... }`"),
    });
}
