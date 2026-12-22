//! Runs `nawia repl` with input from a pipe.

use std::io::Write;
use std::process::{Command, Stdio};

/// Everything that the REPL writes for this input.
fn session(input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_nawia"))
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the nawia binary should start");
    let mut stdin = child.stdin.take().expect("a pipe");
    stdin.write_all(input.as_bytes()).expect("it should read");
    drop(stdin);
    let out = child.wait_with_output().expect("it should end");
    assert_eq!(out.status.code(), Some(0), "{input}");
    assert!(out.stderr.is_empty(), "{input}");
    String::from_utf8(out.stdout).expect("the output is text")
}

#[test]
fn values_with_their_types() {
    let input = "1 + 2\n\"hi\"\n[Some(1.5)]\nprint(\"out\")\n()\nlet x = 5\nx\nfn(a: Int) { a }\n";
    let wanted = "3 : Int
\"hi\" : String
[Some(1.5)] : Array<Option<Float>>
out
5 : Int
<function> : fn(Int) -> Int
";
    assert_eq!(session(input), wanted);
}

/// There is no message about values that nobody uses.
#[test]
fn ignored_values() {
    let input = "let xs = [1]\nxs.first()\nOk(1)\nErr(\"e\")\nNone\n5\nxs.first()\n";
    let wanted = "Some(1) : Option<Int>
Ok(1) : Result<Int, _>
Err(\"e\") : Result<_, String>
None : Option<_>
5 : Int
Some(1) : Option<Int>
";
    assert_eq!(session(input), wanted);
}

#[test]
fn definitions_stay() {
    let input = "struct Point { x: Int, y: Int }
fn to_string(p: Point) -> String { \"({p.x}, {p.y})\" }
let start = Point { x: 1, y: 2 }
fn moved(by: Int) -> Point { Point { x: start.x + by, y: start.y } }
var p = moved(1)
p.y += 10
[p, start]
let bump = fn() { p.x += 1 }
bump()
bump()
p
";
    assert_eq!(
        session(input),
        "[(2, 12), (1, 2)] : Array<Point>\n(4, 12) : Point\n"
    );
}

#[test]
fn input_over_several_lines() {
    let input = "fn sum(xs: Array<Int>) -> Int {
  var sum = 0

  for x in xs { sum += x }
  sum
}
sum([
  1,
  2,
])
1 +
  2
";
    assert_eq!(session(input), "3 : Int\n3 : Int\n");
}

/// Two empty lines end an input that will never be complete, and so does the
/// end of everything.
#[test]
fn input_that_is_given_up() {
    let out = session("let x = [1,\n\n\n5\nprint((2)\n");
    assert!(
        out.starts_with("error[E0103]: this `[` is never closed"),
        "{out}"
    );
    assert!(out.contains("\n\n5 : Int\n"), "{out}");
    assert_eq!(out.matches("error[E0103]").count(), 2, "{out}");
}

#[test]
fn old_code_uses_the_new_function() {
    let input = "fn f() -> Int { 1 }
fn g() -> Int { f() }
fn f() -> Int { 2 }
g()
fn f() -> String { \"three\" }
g()
f()
";
    let wanted = "2 : Int
note: `f` has other types now. Functions from before still use the old one.
2 : Int
\"three\" : String
";
    assert_eq!(session(input), wanted);
}

/// After a mistake or a panic, everything from before is still there.
#[test]
fn mistakes_and_panics() {
    let input = "var xs = [1, 2]\nlet y = xs[5]\ny\nlet y = 1\nxs.push(y)\nxs\n";
    let wanted = "panic: there is no item at index 5

  repl:2:9

  2 | let y = xs[5]
    |         ^^^^^ the array has 2 items

  Indexes start at 0, so the last item is at index 1.

  help: if the item can be missing, use `get`. It returns an Option instead of
  stopping

error[E0201]: there is nothing called `y` here

  repl:2:1

  2 | y
    | ^ not a known name

  help: if it is new, declare it first: `let y = ...`. If it belongs to
  another function, pass it in as a parameter

[1, 2, 1] : Array<Int>
";
    assert_eq!(session(input), wanted);
    let out = session("fn f() -> Int { f() }\nf()\n1\n");
    assert!(out.contains("calls are nested too deeply") && out.ends_with("\n1 : Int\n"));
}

#[test]
fn return_and_question_mark_end_an_input() {
    let input = "let none: Option<Int> = None\nlet x = none?\nSome(3)?\nreturn 5\n1\n";
    assert_eq!(session(input), "None\n3 : Int\n5\n1 : Int\n");
}

#[test]
fn commands() {
    assert_eq!(
        session(":type [1].map(fn(x) { x > 0 })\n:type print(\"not run\")\n:quit\n1\n"),
        "Array<Bool>\nUnit\n"
    );
    assert!(session(":help\n").contains(":quit"));
    assert!(session(":dance\n").contains("no command `:dance`"));
    assert!(session(":type let x = 1\n").contains("there is no value"));
    assert_eq!(session("exit\n"), "help: you can write `:quit`\n");
}
