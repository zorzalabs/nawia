//! Messages about the `?` operator.

use crate::codes;

const PROBLEM: &str = "enum Problem { Missing, Broken(String) }\n\
                       fn read() -> Result<Int, String> { Ok(1) }\n\
                       fn find() -> Option<Int> { None }\n";

snapshots! {
    option_in_result: [
        "fn f(s: String) -> Result<Int, String> {\n  Ok(s.parse_int()? + 1)\n}\n",
        &[PROBLEM, "fn f() -> Result<Int, Problem> {\n  Ok(find()?)\n}\n"].concat(),
    ];
    result_in_option: [
        &[PROBLEM, "fn f() -> Option<Int> {\n  Some(read()?)\n}\n"].concat(),
    ];
    neither: [
        &[PROBLEM, "fn f() -> Int {\n  read()?\n}\n"].concat(),
        &[PROBLEM, "fn main() {\n  let x = find()?\n}\n"].concat(),
        &[PROBLEM, "fn f() -> Option<Int> {\n  [1].each(fn(x) { print(find()?) })\n  None\n}\n"].concat(),
    ];
    other_error: [
        &[PROBLEM, "fn f() -> Result<Int, Problem> {\n  Ok(read()?)\n}\n"].concat(),
    ];
    on_other_values: ["fn f() -> Option<Int> {\n  Some(1?)\n}\n"];
}

#[test]
fn correct_questions() {
    let source = [
        PROBLEM,
        "fn f() -> Result<Float, Problem> {
  let a = read().map_err(Broken)?
  let b = find().ok_or(Missing)?
  let all = [1, 2].map(fn(n) { Some(find()? + n) })
  let more = [1, 2].map(fn(n) {
    let x = read()?
    Ok(x + n)
  })
  let last = more[0].map_err(Broken)?
  Ok((a + b + last + all.length()).to_float())
}
fn g() -> Option<Int> { Some(read().ok()? + find()?) }
",
    ]
    .concat();
    assert_eq!(codes(&source), [""; 0]);
}
