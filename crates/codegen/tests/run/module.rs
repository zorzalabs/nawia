//! Things about the module itself.

use nawia_codegen::compile;
use nawia_diagnostics::SourceFile;
use wasmparser::{Parser, Payload};

use crate::engine::{Closed, checked, run_module};

fn module(source: &str) -> Vec<u8> {
    let file = SourceFile::new("test.nwa", source);
    compile(&checked(&file), &file).expect("it can be compiled")
}

#[test]
fn it_shows_only_what_others_need() {
    let module = module("fn main() { }\n");
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    for payload in Parser::new(0).parse_all(&module) {
        match payload.expect("a section") {
            Payload::ImportSection(section) => {
                for import in section.into_imports() {
                    let import = import.expect("an import");
                    imports.push(format!("{}.{}", import.module, import.name));
                }
            }
            Payload::ExportSection(section) => {
                for export in section {
                    exports.push(export.expect("an export").name.to_string());
                }
            }
            _ => {}
        }
    }
    imports.sort();
    let wasi = ["fd_write", "proc_exit"].map(|name| format!("wasi_snapshot_preview1.{name}"));
    assert_eq!(imports, wasi);
    assert_eq!(exports, ["memory", "_start"]);
}

/// The messages need more memory than the runtime brings.
#[test]
fn many_messages() {
    let lines: String = (0..3000)
        .map(|n| format!("  x = x * x + {n} // a line of its own\n"))
        .collect();
    let source = format!("fn main() {{\n  var x = 0\n{lines}  print(x)\n}}\n");
    let seen = crate::engine::both(&source);
    assert_eq!(seen.code, 101);
}

/// As with `| head`: the program stops, and nothing is wrong.
#[test]
fn nobody_reads_the_output() {
    let module = module("fn main() {\n  while true { print(1) }\n}\n");
    let seen = run_module(&module, Closed::After(10, 64));
    assert_eq!((seen.output.len(), seen.errors.as_str()), (10, ""));
    assert_eq!(seen.code, 0);

    // The disk is full.
    let seen = run_module(&module, Closed::After(10, 51));
    assert_eq!(seen.errors, "error: can't write the output\n");
    assert_eq!(seen.code, 2);
}
