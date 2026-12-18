//! `nawia run FILE`

use std::ffi::OsString;
use std::process::ExitCode;

use nawia_interp::Ending;

use crate::output::Output;
use crate::{FAILURE, check_file, fail, show};

/// The exit codes are in the specification, §9.
pub const FAILED: u8 = 1;
pub const PANIC: u8 = 101;

pub fn run(path: &OsString) -> ExitCode {
    let (file, checked) = match check_file(path) {
        Ok(checked) => checked,
        Err(message) => return fail(&message),
    };
    show(&file, &checked.diagnostics);
    let Some(program) = checked.program else {
        return ExitCode::from(FAILURE);
    };
    if !checked.diagnostics.is_empty() {
        // Between the warnings and the output.
        eprintln!();
    }

    let mut output = Output::new();
    let ending = nawia_interp::run(program, &mut output).ending;
    // All output comes before a message about the ending.
    if let Some(code) = output.finish() {
        return code;
    }
    match ending {
        Ending::Done | Ending::Closed => ExitCode::SUCCESS,
        Ending::Failed(error) => {
            eprintln!("error: {error}");
            ExitCode::from(FAILED)
        }
        Ending::Panic(panic) => {
            show(&file, &[*panic]);
            ExitCode::from(PANIC)
        }
    }
}
