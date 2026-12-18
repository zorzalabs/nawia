//! `Option` and `Result`: their methods, the `?` operator, and a `main` that
//! gives back an error.

use crate::engine::{both, panic_message};

/// The program ends with an error from `main`, which is the last thing that
/// is checked here.
#[test]
fn methods_and_question_marks() {
    let source = r#"
struct Problem { message: String, at: Int }
enum Fault { Small(Int), Odd, Text(String) }

fn to_string(p: Problem) -> String { "{p.message} at {p.at}" }

fn half(n: Int) -> Option<Int> {
  if n % 2 == 0 { Some(n / 2) } else { None }
}

fn quarter(n: Int) -> Option<Int> {
  let h = half(n)?
  half(h)
}

fn check(n: Int) -> Result<Int, Fault> {
  if n < 0 { return Err(Small(n)) }
  if n % 2 == 1 { return Err(Odd) }
  Ok(n)
}

fn both(a: Int, b: Int) -> Result<Array<Int>, Fault> {
  let x = check(a)?
  let y = check(b)?
  Ok([x, y])
}

fn text(n: Int) -> Result<String, Fault> {
  let all = both(n, n + 2)?
  Ok("{all}")
}

fn nothing(ok: Bool) -> Result<Unit, String> {
  if ok { Ok(()) } else { Err("not ok") }
}

fn units(ok: Bool) -> Result<Int, String> {
  nothing(ok)?
  Ok(1)
}

fn first_word(words: Array<Array<String>>) -> Option<String> {
  var rows = words
  let row = rows.pop()?
  var mine = row
  mine.pop()
}

fn main() -> Result<Unit, Problem> {
  print([quarter(8), quarter(6), quarter(3)])
  print([both(2, 4), both(-1, 4), both(2, 3)])
  print([text(2), text(1)])
  print([units(true), units(false)])
  print(first_word([["a", "b"], ["c"]]))
  print(first_word([]))
  let some = Some(5)
  let none: Option<Int> = None
  print([some.is_some(), some.is_none(), none.is_some(), none.is_none()])
  print([some.unwrap_or(0), none.unwrap_or(-1)])
  print([some.map(fn(n) { n * 2 }), none.map(fn(n) { n * 2 })])
  print([some.map(fn(n) { "{n}!" }), none.map(fn(n) { "{n}!" })])
  print([some.and_then(half), Some(8).and_then(half), none.and_then(half)])
  print([some.ok_or("missing"), none.ok_or("missing")])
  print(some.expect("there"))
  let ok: Result<Int, String> = Ok(3)
  let bad: Result<Int, String> = Err("broken")
  print([ok.is_ok(), ok.is_err(), bad.is_ok(), bad.is_err()])
  print([ok.unwrap_or(0), bad.unwrap_or(-1)])
  print([ok.map(fn(n) { n.to_float() + 0.25.sqrt() }), bad.map(fn(n) { n.to_float() })])
  print([ok.map_err(fn(e) { e + "?" }), bad.map_err(fn(e) { e + "?" })])
  print([ok.map_err(Text), bad.map_err(Text)])
  print([ok.and_then(fn(n) { if n > 2 { Err("big") } else { Ok([n]) } }), Ok(1).and_then(fn(n) { if n > 2 { Err("big") } else { Ok([n]) } }), bad.and_then(fn(n) { Ok([n]) })])
  print([ok.ok(), bad.ok()])
  print(ok.expect("fine"))
  let unit: Option<Unit> = Some(())
  print([unit.map(fn(u) { u }), unit.and_then(fn(u) { if u == () { None } else { Some(u) } })])
  print(unit.unwrap_or(()))
  let arrays = Some([1, 2])
  var taken = arrays.unwrap_or([])
  taken.push(3)
  print("{arrays} {taken}")
  nothing(true).map_err(fn(e) { Problem { message: e, at: 1 } })?
  print("still here")
  nothing(false).map_err(fn(e) { Problem { message: e, at: 2 } })?
  print("not here")
  Ok(())
}
"#;
    let wanted = "\
[Some(2), None, None]
[Ok([2, 4]), Err(Small(-1)), Err(Odd)]
[Ok(\"[2, 4]\"), Err(Odd)]
[Ok(1), Err(\"not ok\")]
Some(\"c\")
None
[true, false, false, true]
[5, -1]
[Some(10), None]
[Some(\"5!\"), None]
[None, Some(4), None]
[Ok(5), Err(\"missing\")]
5
[true, false, false, true]
[3, -1]
[Ok(3.5), Err(\"broken\")]
[Ok(3), Err(\"broken?\")]
[Ok(3), Err(Text(\"broken\"))]
[Err(\"big\"), Ok([1]), Err(\"broken\")]
[Some(3), None]
3
[Some(()), None]
()
Some([1, 2]) [1, 2, 3]
still here
";
    let seen = both(source);
    assert_eq!(seen.output, wanted);
    assert_eq!(
        (seen.errors.as_str(), seen.code),
        ("error: not ok at 2\n", 1)
    );
}

#[test]
fn main_gives_back_an_error() {
    for (ty, error, shown) in [
        ("String", "\"no luck\"", "no luck"),
        ("Int", "-3", "-3"),
        ("Unit", "()", "()"),
        ("Array<String>", "[\"a\", \"b\"]", "[\"a\", \"b\"]"),
        ("Option<Float>", "Some(0.5)", "Some(0.5)"),
    ] {
        let seen = both(&format!(
            "fn main() -> Result<Unit, {ty}> {{\n  print(\"before\")\n  Err({error})\n}}\n"
        ));
        assert_eq!(seen.output, "before\n");
        assert_eq!((seen.errors, seen.code), (format!("error: {shown}\n"), 1));
        let seen = both(&format!(
            "fn main() -> Result<Unit, {ty}> {{\n  Ok(())\n}}\n"
        ));
        assert_eq!((seen.errors.as_str(), seen.code), ("", 0));
    }
}

/// `?` in a closure leaves only the closure.
#[test]
fn question_mark_in_a_closure() {
    let seen = both(body!(
        "  let next = fn(n: Option<Int>) -> Option<Int> { Some(n? + 1) }\n  \
         print([next(Some(1)), next(None)])\n  \
         let checked = fn(n: Result<Int, String>) -> Result<String, String> { Ok(\"{n?}\") }\n  \
         print([checked(Ok(1)), checked(Err(\"e\"))])"
    ));
    assert_eq!(seen.output, "[Some(2), None]\n[Ok(\"1\"), Err(\"e\")]\n");
}

#[test]
fn expect_stops_the_program() {
    let message = panic_message(body!(
        "  let found: Option<Int> = None\n  print(Some(1).expect(\"fine\"))\n  \
         print(found.expect(\"nothing was found\\nlook again\"))"
    ));
    assert!(message.contains("panic: nothing was found\n"), "{message}");
    assert!(message.contains("^ this is None"), "{message}");
    assert!(message.contains("  look again\n"), "{message}");

    let message = panic_message(
        "struct Problem { at: Int, why: String }\n\n\
         fn main() {\n  let found: Result<Int, Problem> = Err(Problem { at: 3, why: \"a \\\"b\\\"\" })\n  \
         print(found.expect(\"\"))\n}\n",
    );
    assert!(message.contains("the program gave no reason"), "{message}");
    assert!(
        message.contains("this is Err(Problem { at: 3, why: \"a \\\"b\\\"\" })\n"),
        "{message}"
    );

    // A long error is cut, and one with its own `to_string` uses it.
    let message = panic_message(
        "enum Fault { Long(Array<Int>) }\n\n\
         fn to_string(fault: Fault) -> String {\n  match fault {\n    Long(items) => \"long: {items}\",\n  }\n}\n\n\
         fn main() {\n  var items = [0]\n  for i in 1..40 { items.push(i) }\n  \
         let found: Result<Int, Fault> = Err(Long(items))\n  print(found.expect(\"too long\"))\n}\n",
    );
    assert!(
        message.contains("this is Err(long: [0, 1, 2, "),
        "{message}"
    );
    assert!(message.contains("...\n"), "{message}");
}
