//! Messages about `main`.

use nawia_diagnostics::{Color, SourceFile, render};
use nawia_syntax::parse;
use nawia_types::{Options, check};

use crate::all_codes;

snapshots! {
    wrong_main: [
        "fn main(args: Array<String>, n: Int) { print(args[n]) }\n",
        "fn main() -> Int { 0 }\n",
        "fn main() -> Result<Int, String> { Ok(1) }\n",
        "fn main() -> Result<Unit, fn()> { Ok(()) }\n",
    ];
}

#[test]
fn missing_main() {
    let mut out = String::new();
    for source in [
        "",
        "fn helper() { }\n\n",
        "fn mian() { }\n",
        "let main = 1\n",
    ] {
        let checked = check(source, &parse(source), Options::default());
        assert_eq!(checked.program, None);
        let [only] = &checked.diagnostics[..] else {
            panic!("{checked:?}");
        };
        let file = SourceFile::new("test.nwa", source);
        out.push_str(&render(&file, only, Color::Off));
        out.push_str("\n----------\n\n");
    }
    insta::assert_snapshot!(out);
}

#[test]
fn errors_hide_a_missing_main() {
    let source = "fn f() { oops }\n";
    let checked = check(source, &parse(source), Options::default());
    assert_eq!(checked.diagnostics.len(), 1);
    assert_eq!(checked.diagnostics[0].code, "E0201");
}

#[test]
fn correct_main() {
    let source = "enum Problem { Broken(String) }\nfn main() -> Result<Unit, Problem> { Ok(()) }\n";
    assert_eq!(all_codes(source), [""; 0]);
    assert_eq!(all_codes("fn main() -> Unit { }\n"), [""; 0]);
}
