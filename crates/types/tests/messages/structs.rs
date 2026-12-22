//! Messages about structs, fields and indexes.

use crate::codes;

/// Puts some code after a few structs.
macro_rules! points {
    ($code:literal) => {
        concat!(
            "struct Point { x: Float, y: Float }\nstruct Line { from: Point, to: Point }\n",
            $code,
            "\n"
        )
    };
}

snapshots! {
    literals: [
        points!("fn f() -> Point { Point { x: 1.0, y: 2 } }"),
        points!("fn f() -> Point { Point { x: 1.0 } }"),
        points!("fn f() -> Line { Line { form: f().from, to: f().to } }"),
        points!("fn f() -> Point { Point { x: 1.0, y: 2.0, x: 3.0 } }"),
        points!("fn f() -> Point { Pont { x: 1.0, y: 2.0 } }"),
        "enum Shape { Circle }\nfn f() -> Shape { Shape { size: 1 } }\n",
        points!("fn f() -> Point { Point { x: 1.0, y: [2.0] } }"),
    ];
    fields: [
        points!("fn f(p: Point) -> Float { p.z }"),
        points!("fn f(l: Line) -> Float { l.form.x + l.form.y }"),
        points!("fn f(n: Int) -> Int { n.x }"),
        points!("fn f(p: Option<Point>) -> Float { p.x }"),
        points!("fn f(l: Line) -> Float { l.from }"),
    ];
    changes: [
        points!("fn f(p: Point) {\n  p.x = 1.0\n}"),
        points!("fn f() {\n  var l = f()\n  let p = Point { x: 1.0, y: 1.0 }\n  p.x += 1.0\n}"),
        points!("fn f(line: Line) {\n  var l = line\n  l.from.x = \"a\"\n}"),
    ];
    indexes: [
        body!("  let x = 5[0]"),
        body!("  let x = \"abc\"[0]"),
        body!("  let x = [1][\"0\"]"),
        body!("  var xs = [[1]]\n  xs[0][0] = \"a\""),
        body!("  let xs = [1]\n  xs[0] = 2"),
    ];
}

#[test]
fn places() {
    let source = points!(
        "struct Drawing { lines: Array<Line> }
fn f(drawing: Drawing) -> Float {
  var d = drawing
  d.lines[0].from.x = 1.0
  d.lines[1].to.y += d.lines[0].from.x
  d.lines[0].from = Point { y: 1.0, x: 2.0 }
  d.lines = []
  d.lines[0].to.y
}"
    );
    assert_eq!(codes(source), [""; 0]);
}

#[test]
fn a_broken_struct_gives_one_error() {
    let source =
        "struct A { x: Oops }\nfn f(a: A) -> Int {\n  let x: Int = a.x\n  a.x.y + a.x[0]\n}\n";
    assert_eq!(codes(source), ["E0202"]);
    let source = "fn f(a: Oops) -> Int {\n  let b = Oops { x: 1 }\n  a.x + b.y\n}\n";
    assert_eq!(codes(source), ["E0202"]);
}
