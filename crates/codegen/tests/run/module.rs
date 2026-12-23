//! Things about the module itself.

use nawia_codegen::compile;
use nawia_diagnostics::SourceFile;
use wasmparser::{Parser, Payload};

use crate::engine::{Closed, checked, run_module};

fn module(source: &str) -> Vec<u8> {
    let file = SourceFile::new("test.nwa", source);
    compile(&checked(&file), &file)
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

/// Every module carries its runtime, and most of the usual runtime is the
/// code that writes a Float as text. A program that never does that gets a
/// runtime without it, and is less than half as big.
#[test]
fn only_programs_that_write_floats_carry_the_code_for_it() {
    let without = [
        "fn main() { }\n",
        "fn main() {\n  print(\"hello {1 + 2}\")\n  print([Some(1), None])\n}\n",
        // Maths with Floats is no text.
        "fn main() {\n  let x = 1.5 * 2.0\n  print(x.sqrt() > 1.0)\n  print(x.round() == 3.0)\n}\n",
        "struct Point { x: Float, y: Float }\n\nfn main() {\n  \
         let p = Point { x: 1.0, y: 2.0 }\n  print(p == p)\n}\n",
    ];
    for source in without {
        let size = module(source).len();
        assert!(size < 16_000, "{size} bytes\n{source}");
        crate::engine::both(source);
    }
    // A Float that is written, also where it is hard to see.
    let with = [
        "fn main() {\n  print(1.5)\n}\n",
        "fn main() {\n  print(\"{0.1 + 0.2}\")\n}\n",
        "fn main() {\n  print(1.5.to_string().length())\n}\n",
        "struct Point { x: Float, y: Float }\n\nfn main() {\n  \
         print([Some(Point { x: 1.0, y: 2.0 })])\n}\n",
        "fn main() {\n  let far: Result<Int, Float> = Err(2.5)\n  print(far.expect(\"no\"))\n}\n",
        "fn main() -> Result<Unit, Float> {\n  Err(2.5)\n}\n",
        "fn main() {\n  print((0.0 / 0.0).to_int())\n}\n",
        "fn main() {\n  let show = print\n  show(2.5)\n}\n",
        "fn main() {\n  var prices: Map<String, Float> = [:]\n  prices[\"tea\"] = 2.5\n  \
         print(prices.entries())\n}\n",
    ];
    for source in with {
        let size = module(source).len();
        assert!(size > 30_000, "{size} bytes\n{source}");
        crate::engine::both(source);
    }
}
