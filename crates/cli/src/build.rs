//! `nawia build FILE`

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::{FAILURE, check_file, fail, show};

const USAGE: &str = "nawia build FILE -o out.wasm";

pub fn build(args: &[OsString]) -> ExitCode {
    let (path, out) = match read(args) {
        Ok(read) => read,
        Err(message) => return fail(&format!("{message}\n\nhelp: {USAGE}")),
    };
    let (file, checked) = match check_file(path) {
        Ok(checked) => checked,
        Err(message) => return fail(&message),
    };
    show(&file, &checked.diagnostics);
    let Some(program) = checked.program else {
        return ExitCode::from(FAILURE);
    };
    let module = match nawia_codegen::compile(&program, &file) {
        Ok(module) => module,
        Err(missing) => {
            if !checked.diagnostics.is_empty() {
                // Between the warnings and the errors.
                eprintln!();
            }
            show(&file, &missing);
            return ExitCode::from(FAILURE);
        }
    };
    if is_same_file(Path::new(path), &out) {
        return fail(&format!(
            "`{}` is the program itself, and it would be lost\n\nhelp: {USAGE}",
            out.display()
        ));
    }
    match std::fs::write(&out, module) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&format!("can't write `{}`: {error}", out.display())),
    }
}

/// The program and where the module goes. Without `-o`, that is next to the
/// program, with the same name.
fn read(args: &[OsString]) -> Result<(&OsString, PathBuf), String> {
    let mut path = None;
    let mut out = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == OsStr::new("-o") {
            let name = args.next().ok_or("`-o` needs the name of a file")?;
            if out.replace(PathBuf::from(name)).is_some() {
                return Err("`build` can write only one file".to_string());
            }
        } else if arg.to_string_lossy().starts_with('-') {
            return Err(format!("`build` doesn't know `{}`", arg.to_string_lossy()));
        } else if path.replace(arg).is_some() {
            return Err("`build` needs one file".to_string());
        }
    }
    let path = path.ok_or("`build` needs one file")?;
    let out = out.unwrap_or_else(|| Path::new(path).with_extension("wasm"));
    Ok((path, out))
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        // The second one isn't there yet.
        _ => false,
    }
}
