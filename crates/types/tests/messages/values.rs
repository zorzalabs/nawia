//! Messages about values, names and types that are worked out.

use crate::codes;

snapshots! {
    unknown_name: [
        body!("  let count = 1\n  let next = cuont"),
        body!("  println"),
        body!("  let first = [1]\n  let y = banana"),
    ];
    misspelled_keyword_as_a_name: [
        body!("  let ready = ture"),
        body!("  while true {\n    brek\n  }"),
        body!("  retrun"),
    ];
    unknown_name_many_times: [
        "fn a() {\n  let total = 1\n  let x = [totl, totl]\n  let y = totl\n}\n\
         fn b() -> Int {\n  totl\n}\n",
    ];
    variable_declared_twice: [body!("  let x = 1\n  let x = 2")];
    annotation: [
        body!("  let x: Int = \"one\""),
        body!("  let x: Float = 1"),
        body!("  let x: String = 1.5"),
        body!("  let x: Int = 1.5"),
        body!("  let x: Int = \"12\""),
        body!("  let x: Option<Int> = 1"),
        body!("  let x: Array<Int> = [1, 2.0, 3]"),
        body!("  let x: Int = main"),
        body!("  let x: Int = { let y = 1 }"),
        body!("  let x: Int = ()"),
    ];
    result: [
        "fn one() -> Int {\n  \"one\"\n}\n",
        "fn one() -> Int {\n  let x = 1\n}\n",
    ];
    array_items: [body!("  let xs = [1, \"two\", 3]")];
    change_of_let: [body!("  let x = 1\n  x = 2\n  x = 3")];
    change_of_param: ["fn f(age: Int) {\n  age = 2\n}\n"];
    change_of_function: [body!("  main = 1")];
    assignment: [body!("  var x = 1\n  x = \"two\"")];
    decided_later: [
        body!("  var xs = []\n  xs = [1]\n  xs = [\"a\"]"),
        body!("  var xs = []\n  xs = [xs]"),
    ];
    undecided: [body!("  let xs = []")];
}

#[test]
fn a_broken_value_gives_one_error() {
    assert_eq!(
        codes(body!(
            "  let x = oops\n  let y: Int = x\n  let z: String = [x]"
        )),
        ["E0201", "E0301"]
    );
    assert_eq!(codes(body!("  let x = oops\n  let y = []")), ["E0201"]);
}

#[test]
fn names_with_the_wrong_kind_of_letter() {
    let source = "fn Twice() -> Int {\n  let Total = 1\n  total\n}\n";
    assert_eq!(codes(source), ["E0114", "E0114"]);
}
