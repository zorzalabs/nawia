//! Methods that every program has.

use crate::library_cases::CASES;
use crate::{gives, output};

#[test]
fn of_the_library() {
    gives(CASES);
}

/// A function of the program may print, so the order in which `sorted_by`
/// asks it is part of what a program does.
#[test]
fn sorting_asks_in_a_fixed_order() {
    let source = body!(
        "  let sorted = [3, 1, 2, 5, 4].sorted_by(fn(a, b) {
    print(\"{a} before {b}?\")
    a < b
  })
  print(sorted)"
    );
    let wanted = "1 before 3?\n5 before 2?\n2 before 1?\n2 before 3?\n5 before 3?\n\
                  4 before 1?\n4 before 2?\n4 before 3?\n4 before 5?\n[1, 2, 3, 4, 5]\n";
    assert_eq!(output(source), wanted);
}

#[test]
fn of_numbers() {
    gives(&[
        ("3.to_float()", "3.0"),
        ("9.0.sqrt()", "3.0"),
        ("(-1.0).sqrt()", "NaN"),
        ("3.to_string() + \"!\"", "3!"),
        ("true.to_string()", "true"),
    ]);
}

#[test]
fn of_strings() {
    gives(&[
        ("\"żółw 🐢\".length()", "6"),
        ("\"\".is_empty()", "true"),
        ("\"żó🐢\".chars()", "[\"ż\", \"ó\", \"🐢\"]"),
        ("\"żółw\".slice(1, 3)", "ół"),
        ("\"abc\".slice(3, 3) == \"\"", "true"),
        ("\"abc\".contains(\"bc\")", "true"),
        ("\"abc\".starts_with(\"b\")", "false"),
        ("\"abc\".ends_with(\"\")", "true"),
        ("\"a\".code_point()", "97"),
        ("\"🐢🐢\".code_point()", "128034"),
    ]);
}

#[test]
fn reading_numbers() {
    let ints = [
        ("42", "Some(42)"),
        ("-7", "Some(-7)"),
        ("+7", "Some(7)"),
        ("9223372036854775807", "Some(9223372036854775807)"),
        ("9223372036854775808", "None"),
        ("", "None"),
        ("-", "None"),
        (" 1", "None"),
        ("1.0", "None"),
        ("1_000", "None"),
    ];
    for (text, wanted) in ints {
        gives(&[(&format!("\"{text}\".parse_int()"), wanted)]);
    }
    let floats = [
        ("1.5", "Some(1.5)"),
        ("-2", "Some(-2.0)"),
        ("1e3", "Some(1000.0)"),
        ("2.5E-3", "Some(0.0025)"),
        ("+1.5", "Some(1.5)"),
        (".5", "None"),
        ("1.", "None"),
        ("1.e5", "None"),
        ("1e999", "None"),
        ("inf", "None"),
        ("NaN", "None"),
        ("e", "None"),
        ("1.2.3", "None"),
        ("1,5", "None"),
        ("", "None"),
    ];
    for (text, wanted) in floats {
        gives(&[(&format!("\"{text}\".parse_float()"), wanted)]);
    }
}

#[test]
fn of_arrays() {
    gives(&[
        ("[1, 2].length()", "2"),
        ("[1].is_empty()", "false"),
        ("[1, 2].get(1)", "Some(2)"),
        ("[1, 2].get(2)", "None"),
        ("[1, 2].get(-1)", "None"),
        ("[1, 2].first()", "Some(1)"),
        ("[1, 2].last()", "Some(2)"),
        ("[1, 2, 3].map(fn(x) { x * 2 })", "[2, 4, 6]"),
        ("[1, 2, 3].map(Some)", "[Some(1), Some(2), Some(3)]"),
        ("[1, 2, 3].filter(fn(x) { x != 2 })", "[1, 3]"),
        ("[1, 2, 3].fold(\"\", fn(text, x) { \"{text}{x}\" })", "123"),
        ("[1, 2, 3].any(fn(x) { x > 2 })", "true"),
        ("[1, 2, 3].all(fn(x) { x > 2 })", "false"),
        ("[1, 2, 3].find(fn(x) { x > 1 })", "Some(2)"),
        ("[1, 2, 3].find(fn(x) { x > 3 })", "None"),
        ("[[1], [2]].contains([2])", "true"),
        ("[1, 2, 3].slice(1, 3)", "[2, 3]"),
        ("[1, 2, 3].slice(0, 0)", "[]"),
        ("[1].concat([2, 3])", "[1, 2, 3]"),
        ("[\"a\", \"b\"].join(\", \")", "a, b"),
        ("[1, 2].to_string() + \"!\"", "[1, 2]!"),
    ]);
}

#[test]
fn that_change_an_array() {
    let source = body!(
        "  var xs = [1, 2, 3]
  xs.push(4)
  xs.insert(0, 0)
  xs.insert(5, 5)
  xs.remove(1)
  print(xs)
  print([xs.pop(), xs.pop()])
  print(xs)
  xs.clear()
  print(xs.pop())
  xs.push(9)
  print(xs)"
    );
    assert_eq!(
        output(source),
        "[0, 2, 3, 4, 5]\n[Some(5), Some(4)]\n[0, 2, 3]\nNone\n[9]\n"
    );
}

/// `any`, `all` and `find` stop as soon as they know the answer.
#[test]
fn searching_stops_early() {
    let source = body!(
        "  let look = fn(x: Int) {
    print(x)
    x == 2
  }
  print([1, 2, 3].any(look))
  print([1, 2, 3].all(look))
  print([1, 2, 3].find(look))"
    );
    assert_eq!(output(source), "1\n2\ntrue\n1\nfalse\n1\n2\nSome(2)\n");
}

#[test]
fn of_options_and_results() {
    let source = "
fn ok(n: Int) -> Result<Int, String> { Ok(n) }
fn err(text: String) -> Result<Int, String> { Err(text) }
fn small(n: Int) -> Option<Int> { if n < 10 { Some(n) } else { None } }
fn even(n: Int) -> Result<Int, String> { if n % 2 == 0 { ok(n) } else { err(\"odd\") } }

fn main() {
  let none: Option<Int> = None
  print([Some(1).is_some(), none.is_some(), Some(1).is_none(), none.is_none()])
  print(Some(1).unwrap_or(5) + none.unwrap_or(5))
  print([Some(1).map(fn(x) { x + 1 }), none.map(fn(x) { x + 1 })])
  print([Some(5).and_then(small), Some(50).and_then(small), none.and_then(small)])
  print([Some(1).ok_or(\"no\"), none.ok_or(\"no\")])
  print(Some(1).expect(\"there\"))

  print([ok(1).is_ok(), err(\"e\").is_ok(), ok(1).is_err(), err(\"e\").is_err()])
  print(ok(1).unwrap_or(5) + err(\"e\").unwrap_or(5))
  print([ok(1).map(fn(x) { x + 1 }), err(\"e\").map(fn(x) { x + 1 })])
  print([ok(1).map_err(fn(e) { e.length() }), err(\"four\").map_err(fn(e) { e.length() })])
  print([ok(2).and_then(even), ok(3).and_then(even), err(\"e\").and_then(even)])
  print([ok(1).ok(), err(\"e\").ok()])
  print(ok(1).expect(\"fine\"))
}
";
    let wanted = "\
[true, false, false, true]
6
[Some(2), None]
[Some(5), None, None]
[Ok(1), Err(\"no\")]
1
[true, false, false, true]
6
[Ok(2), Err(\"e\")]
[Ok(1), Err(4)]
[Ok(2), Err(\"odd\"), Err(\"e\")]
[Some(1), None]
1
";
    assert_eq!(output(source), wanted);
}

/// The function may change the array that the method walks.
#[test]
fn changing_an_array_while_a_method_walks_it() {
    let source = body!(
        "  var xs = [1, 2, 3]
  xs.each(fn(x) { xs.push(x * 10) })
  print(xs)"
    );
    assert_eq!(output(source), "[1, 2, 3, 10, 20, 30]\n");
}
