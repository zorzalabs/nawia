//! The programs in `examples` do the same in the interpreter, in wasmtime and
//! in Node.

use std::path::PathBuf;
use std::process::Command;

use nawia_codegen::compile;
use nawia_diagnostics::SourceFile;

use crate::engine::{Seen, both, checked, output};

/// Every example, with the output that it should give.
fn examples() -> Vec<(PathBuf, String, String)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut found = Vec::new();
    for file in std::fs::read_dir(folder).expect("the folder should be there") {
        let path = file.expect("a file").path();
        if path.extension().is_none_or(|extension| extension != "nwa") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("text");
        let wanted = std::fs::read_to_string(path.with_extension("out"));
        found.push((path, source, wanted.expect("the output")));
    }
    assert!(found.len() >= 6, "only {} examples", found.len());
    found
}

/// Compiles a program and runs it in Node. `None` if there is no Node.
fn in_node(name: &str, source: &str) -> Option<Seen> {
    if Command::new("node").arg("--version").output().is_err() {
        // On a machine without Node this can't be tested. CI has it.
        assert!(std::env::var_os("CI").is_none(), "CI needs Node");
        eprintln!("skipped: there is no `node` to run programs in");
        return None;
    }
    let host = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/run/host.mjs");
    let source = SourceFile::new("test.nwa", source);
    let compiled = compile(&checked(&source), &source).expect("it can be compiled");
    let module = format!("{}/node_{name}.wasm", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&module, &compiled).expect("a place for the module");
    let out = Command::new("node").args([host, &module]).output();
    let out = out.expect("node should run");
    Some(Seen {
        output: String::from_utf8_lossy(&out.stdout).into_owned(),
        errors: String::from_utf8_lossy(&out.stderr).into_owned(),
        code: out.status.code().expect("an exit code"),
    })
}

#[test]
fn in_the_interpreter_and_in_wasmtime() {
    for (path, source, wanted) in examples() {
        assert_eq!(output(&source), wanted, "{path:?}");
    }
}

/// Node has the engine of Chrome. A browser gives a program the same two
/// functions as `host.mjs` does.
#[test]
fn in_node_too() {
    for (path, source, wanted) in examples() {
        let name = path.file_stem().expect("a name").to_string_lossy();
        let Some(seen) = in_node(&name, &source) else {
            return;
        };
        assert_eq!(seen.errors, "", "{path:?}");
        assert_eq!((seen.output, seen.code), (wanted, 0), "{path:?}");
    }
}

/// A panic and an `Err` from `main` look the same in Node as everywhere else.
#[test]
fn endings_in_node() {
    for (name, source) in [
        (
            "panic",
            "fn main() {\n  let xs = [1, 2].map(fn(n) { n * 2 })\n  print(xs)\n  print(xs[2])\n}\n",
        ),
        (
            "error",
            "fn main() -> Result<Unit, String> {\n  print(\"start\")\n  \
             let n = \"12x\".parse_int().ok_or(\"no number\")?\n  print(n)\n  Ok(())\n}\n",
        ),
    ] {
        let wanted = both(source);
        assert_ne!(wanted.code, 0);
        let Some(seen) = in_node(name, source) else {
            return;
        };
        assert_eq!(seen, wanted);
    }
}
