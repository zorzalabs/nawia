//! Measures how much of the call stack the interpreter needs. If a level needed
//! more than the host was told, deep recursion could crash the process instead
//! of giving a clean panic.

use std::ops::ControlFlow;

use nawia_interp::{Ending, Host, STACK_PER_LEVEL, run};
use nawia_syntax::parse;
use nawia_types::{Options, check};

const DEPTH: usize = 2000;

/// Remembers how far down the stack was at the first and at the last `print`.
#[derive(Default)]
struct Meter {
    first: Option<usize>,
    last: usize,
}

impl Host for Meter {
    fn print(&mut self, line: &str) -> ControlFlow<()> {
        // The address of something on the stack.
        self.last = (&raw const line).addr();
        self.first.get_or_insert(self.last);
        ControlFlow::Continue(())
    }

    fn max_depth(&self) -> usize {
        DEPTH
    }
}

/// Runs a program that prints in every call and never ends by itself.
fn bytes_per_level(source: &'static str) -> usize {
    let measure = move || {
        let checked = check(source, &parse(source), Options::default());
        let program = checked.program.unwrap_or_else(|| panic!("{source}"));
        let mut meter = Meter::default();
        let ending = run(program, &mut meter).ending;
        assert!(matches!(ending, Ending::Panic(_)), "{source}");
        meter.first.expect("it prints").abs_diff(meter.last) / DEPTH
    };
    let thread = std::thread::Builder::new().stack_size(256 << 20);
    thread
        .spawn(measure)
        .expect("a thread")
        .join()
        .expect(source)
}

#[test]
fn a_level_needs_no_more_stack_than_the_host_is_told() {
    let programs = [
        "fn f() { print(1) f() }".replace(") f", ")\n  f"),
        "fn f() -> Int {\n  print(1)\n  1 + f()\n}".to_string(),
        "fn f() -> Int {\n  print(1)\n  -f()\n}".to_string(),
        "fn f() -> Int {\n  print(1)\n  if f() == 1 { 1 } else { 2 }\n}".to_string(),
        "fn f() -> Int {\n  print(1)\n  match f() { 1 => 1, _ => 2 }\n}".to_string(),
        "fn f() -> Int {\n  print(1)\n  match 1 { n if n == f() => 1, _ => f() }\n}".to_string(),
        "fn f() {\n  print(1)\n  while true { for _ in 0..1 { for _ in [1] { f() } } }\n}"
            .to_string(),
        "fn f() -> Int {\n  print(1)\n  let x = [f()]\n  x[0]\n}".to_string(),
        "fn f() -> Int {\n  print(1)\n  var x = [0]\n  x[f()] = f()\n  x[0]\n}".to_string(),
        "fn f() -> Int {\n  print(1)\n  var x = [0]\n  x.push(f())\n  x[0]\n}".to_string(),
        "fn f() -> String {\n  print(1)\n  \"a{f()}\"\n}".to_string(),
        "fn f() -> Option<Int> {\n  print(1)\n  Some(f()?)\n}".to_string(),
        "fn f() {\n  print(1)\n  [1].each(fn(x) { f() })\n}".to_string(),
        "fn f() {\n  print(1)\n  let g = fn() { f() }\n  g()\n}".to_string(),
        "fn f() {\n  print(1)\n  let x = Some(1).map(fn(x) { f() })\n}".to_string(),
        "fn f() -> Result<Int, Int> {\n  print(1)\n  Ok(1).and_then(fn(x) { f() })\n}".to_string(),
        "fn f() {\n  print(S { x: 1 })\n}\nstruct S { x: Int }\nfn to_string(s: S) -> String {\n  \
         print(1)\n  \"{[s]}\"\n}"
            .to_string(),
        "struct S { x: Int }\nfn f() -> S {\n  print(1)\n  S { x: f().x }\n}".to_string(),
    ];
    let mut worst = 0;
    for program in programs {
        let main = if program.contains("-> ") && !program.starts_with("fn f() {") {
            "fn main() { let _ = f() }"
        } else {
            "fn main() { f() }"
        };
        let source: &'static str = format!("{program}\n{main}\n").leak();
        let bytes = bytes_per_level(source);
        println!("{bytes:>5}  {}", source.replace('\n', " "));
        worst = worst.max(bytes);
    }
    assert!(worst * 5 / 4 <= STACK_PER_LEVEL, "{worst} bytes");
}

/// A function can be so deep itself that it needs the last levels before its
/// next call.
#[test]
fn the_limit_holds_inside_of_a_function() {
    let parens = |inner: &str| format!("{}{inner}{}", "1 + (".repeat(90), ")".repeat(90));
    let source = format!(
        "fn f() -> Int {{\n  print(1)\n  {}\n}}\nfn main() {{ print(f()) }}\n",
        parens("f()")
    );
    bytes_per_level(source.leak());
}
