//! Messages about variants of enums.

use crate::codes;

/// Puts some code after a few types.
macro_rules! shapes {
    ($code:literal) => {
        concat!(
            "struct Point { x: Float, y: Float }\nenum Shape { Circle(Point, Float), Empty }\n",
            $code,
            "\n"
        )
    };
}

snapshots! {
    unknown: [
        shapes!("fn f() -> Shape { Cirle(f(), 1.0) }"),
        shapes!("fn f() -> Shape { Shape.Square }"),
        shapes!("fn f() -> Point { Point(1.0, 2.0) }"),
        shapes!("fn f() -> Shape { Shape }"),
        shapes!("fn f() -> Point { Point.Empty }"),
        shapes!("fn f() -> Shape { empty }"),
        body!("  let x = True"),
        body!("  let x: Option<Int> = Null"),
    ];
    several: [
        "enum A { X, Y }\nenum B { X, Z }\nfn f() -> B { X }\nfn g() {\n  let x = X\n}\n",
        "enum Tree { None, Node(Int) }\nfn f() -> Option<Int> { None }\n",
    ];
    values: [
        shapes!("fn f(p: Point) -> Shape { Circle(p, 1) }"),
        shapes!("fn f(p: Point) -> Shape { Circle(p) }"),
        shapes!("fn f() -> Shape { Empty() }"),
        shapes!("fn f() -> Shape { Empty(1) }"),
        shapes!("fn f() -> Shape { Circle }"),
    ];
    option_and_result: [
        body!("  let x: Option<Int> = Some(\"a\")"),
        body!("  let x: Result<Int, String> = Err(1)"),
        body!("  let x: Int = Some(1)"),
        body!("  let x: Int = Ok(1)"),
    ];
    undecided: [
        body!("  let x = None"),
        body!("  let x = Ok(1)"),
        body!("  let x = Err(1)"),
    ];
}

#[test]
fn correct_variants() {
    let source = shapes!(
        "enum Json { Empty, List(Array<Json>), Number(Float) }
fn f(p: Point) -> Shape { Shape.Circle(p, 1.0) }
fn g() -> fn(Float) -> Json { Number }
fn h() -> Json { List([Json.Empty, Number(1.0), List([])]) }
fn i() -> Result<Option<Int>, String> {
  var x = None
  x = Some(1)
  if x == Option.None { Err(\"nothing\") } else { Ok(x) }
}"
    );
    assert_eq!(codes(source), [""; 0]);
}

#[test]
fn functions_with_a_capital_letter() {
    let source = "fn Double(N: Int) -> Int { N * 2 }\nfn f() -> Int { Double(3) + double(4) }\n";
    assert!(codes(source).iter().all(|&code| code == "E0114"));
}
