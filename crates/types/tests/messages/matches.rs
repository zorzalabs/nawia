//! Messages about `match` and patterns.

use crate::codes;

/// Puts arms for a `Shape` into a function.
macro_rules! shape {
    ($arms:literal) => {
        concat!(
            "struct Point { x: Int, y: Int }\n\
             enum Shape { Circle(Point, Float), Square(Float), Empty }\n\
             enum Color { Red, Green }\n\
             fn f(s: Shape) -> Float {\n  match s {\n",
            $arms,
            "\n    _ => 0.0,\n  }\n}\n"
        )
    };
}

snapshots! {
    pattern_types: [
        shape!("    5 => 1.0,"),
        shape!("    Red => 1.0,"),
        shape!("    Cirle(_, r) => r,"),
        shape!("    Square(\"a\") => 1.0,"),
        shape!("    Color.Red => 1.0,"),
        shape!("    Point { x, y } => 1.0,"),
        "fn f(n: Option<Int>) -> Int {\n  match n {\n    5 => 1,\n    _ => 2,\n  }\n}\n",
        "fn f(n: Float) -> Int {\n  match n {\n    5 => 1,\n    _ => 2,\n  }\n}\n",
    ];
    pattern_counts: [
        shape!("    Circle(r) => 1.0,"),
        shape!("    Circle => 1.0,"),
        shape!("    Empty(_) => 1.0,"),
    ];
    names: [
        shape!("    Circle(Point { x: a, y: a }, _) => 1.0,"),
        shape!("    Circle(_, r) | Square(_) => r,"),
        shape!("    Square(r) | Circle(r, _) => 1.0,"),
        shape!("    Square(r) => { r = 1.0\n      r },"),
    ];
    struct_patterns: [
        shape!("    Circle(Point { x }, r) => r,"),
        shape!("    Circle(Point { x, z }, r) => r,"),
        shape!("    Circle(Point { x, x: 1, .. }, r) => r,"),
    ];
    arms: [
        shape!("    Square(r) => \"a\","),
        shape!("    Square(r) if r => r,"),
        body!("  let x = match 1 {\n    1 => \"one\",\n    _ => 2,\n  }"),
    ];
    maps: [body!("  let ages = [\"Ada\": 36]\n  let x = ages[\"Ada\"] + 1")];
}

#[test]
fn correct_patterns() {
    let source = shape!(
        "    Circle(Point { x: 0, .. }, r) | Circle(Point { x: 1 | 2..=5, y: _ }, r) if r > 1.0 => r,
    Shape.Square(r) | Circle(_, r) => r,"
    );
    assert_eq!(codes(source), [""; 0]);
    let decided_by_patterns = "fn f() -> Int {
  var x = None
  let y = match x { Some(n) => n + 1, None => 0 }
  x = Some(2)
  y
}
";
    assert_eq!(codes(decided_by_patterns), [""; 0]);
}

#[test]
fn broken_patterns_give_one_error() {
    assert_eq!(codes(shape!("    Cirle(p, r) => r + p.x,")), ["E0203"]);
    assert_eq!(codes(shape!("    Pont { x, y: z } => x + z,")), ["E0202"]);
    assert_eq!(codes(shape!("    Circle(r) => r,")), ["E0403"]);
    let subject = "fn f() -> Int {\n  match oops {\n    Some(x) => x,\n    5 => 1,\n  }\n}\n";
    assert_eq!(codes(subject), ["E0201"]);
}
