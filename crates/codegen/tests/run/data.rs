//! Structs, enums and `match`.

use crate::engine::output;

#[test]
fn structs() {
    let source = "
struct Point { x: Float, y: Float }
struct Line { from: Point, to: Point, name: String, nothing: Unit, dashed: Bool }
struct Wrapper { inside: Int }

let origin = Point { x: 0.0, y: 0.0 }

fn step(name: String) -> Float {
  print(name)
  1.5
}

fn main() {
  let p = Point { y: step(\"y first\"), x: step(\"then x\") }
  print(p)
  print(p.x + p.y)
  let line = Line { from: origin, to: p, name: \"a \\\"line\\\"\", nothing: (), dashed: true }
  print(line)
  print(line.to.y)
  print(line.nothing)
  print(\"{line.name} {line.from} {Wrapper { inside: 7 }.inside}\")
  print(Wrapper { inside: -1 }.to_string() + \"!\")
}
";
    let wanted = "\
y first
then x
Point { x: 1.5, y: 1.5 }
3.0
Line { from: Point { x: 0.0, y: 0.0 }, to: Point { x: 1.5, y: 1.5 }, name: \"a \\\"line\\\"\", nothing: (), dashed: true }
1.5
()
a \"line\" Point { x: 0.0, y: 0.0 } 7
Wrapper { inside: -1 }!
";
    assert_eq!(output(source), wanted);
}

#[test]
fn enums_and_match() {
    let source = "
struct Point { x: Int, y: Int }

enum Shape {
  Dot,
  Circle(Point, Int),
  Line(Point, Point),
  Named(String, Shape),
  Empty(Unit),
}

enum Color { Red, Green, Blue }

fn describe(shape: Shape) -> String {
  match shape {
    Dot => \"a dot\",
    Circle(Point { x: 0, y: 0 }, r) => \"a circle around the middle, {r} wide\",
    Circle(Point { x, .. }, 1 | 2 | 3) if x > 10 => \"a small circle far right\",
    Circle(center, r) => \"a circle at {center} with {r}\",
    Line(a, b) if a.x == b.x => \"a line straight up\",
    Line(Point { x: x1, y }, Point { x: x2, y: _ }) => \"a line from {x1} to {x2} at {y}\",
    Named(\"nobody\", _) => \"nothing with a name\",
    Named(name, Dot | Empty(_)) => \"a small thing called {name}\",
    Named(name, inner) => \"{name}: {describe(inner)}\",
    Empty(nothing) => \"empty {nothing}\",
  }
}

fn size(n: Int) -> String {
  match n {
    0 => \"zero\",
    1 | 2 | 3 => \"a few\",
    4..=99 => \"many\",
    -5..0 => \"a bit less than nothing\",
    n if n < 0 => \"less than nothing\",
    _ => \"too many to count\",
  }
}

fn main() {
  let p = Point { x: 20, y: 5 }
  let shapes_a = Circle(Point { x: 0, y: 0 }, 9)
  print(describe(Dot))
  print(describe(shapes_a))
  print(describe(Circle(p, 2)))
  print(describe(Circle(p, 4)))
  print(describe(Line(p, Point { x: 20, y: 0 })))
  print(describe(Line(p, Point { x: 1, y: 0 })))
  print(describe(Named(\"nobody\", Dot)))
  print(describe(Named(\"tiny\", Empty(()))))
  print(describe(Named(\"round\", Named(\"inner\", shapes_a))))
  print(describe(Empty(())))
  print(Named(\"x\", Line(p, p)))
  print(Dot)
  print(Empty(()))
  print(size(0) + size(2) + size(50) + size(-3) + size(-5) + size(-6) + size(100))
  let color = Color.Green
  print(match color { Red => 1, Green => 2, Blue => 3 })
  print(match true { true => \"yes\", false => \"no\" })
  print(match 1.5 { x => x * 2.0 })
  print(match () { _ => \"unit\" })
  match color { Green => print(\"green\"), _ => { } }
  let found = match \"b\" { \"a\" => 1, \"b\" => 2, _ => 3 }
  print(found)
}
";
    let wanted = "\
a dot
a circle around the middle, 9 wide
a small circle far right
a circle at Point { x: 20, y: 5 } with 4
a line straight up
a line from 20 to 1 at 5
nothing with a name
a small thing called tiny
round: inner: a circle around the middle, 9 wide
empty ()
Named(\"x\", Line(Point { x: 20, y: 5 }, Point { x: 20, y: 5 }))
Dot
Empty(())
zeroa fewmanya bit less than nothinga bit less than nothingless than nothingtoo many to count
2
yes
3.0
unit
green
2
";
    assert_eq!(output(source), wanted);
}

#[test]
fn options_and_results_are_enums() {
    let source = "
fn half(n: Int) -> Option<Int> {
  if n % 2 == 0 { Some(n / 2) } else { None }
}

fn check(n: Int) -> Result<Int, String> {
  if n < 0 { return Err(\"too small\") }
  Ok(n)
}

fn main() {
  print(half(4))
  print(half(5))
  print(check(1))
  print(check(-1))
  print(Some(Some(\"deep\")))
  let nothing: Option<Unit> = Some(())
  print(nothing)
  let fine: Result<Unit, Int> = Ok(())
  print(fine)
  match half(10) {
    Some(5) => print(\"five\"),
    Some(n) => print(n),
    None => print(\"odd\"),
  }
  match check(-4) {
    Ok(n) => print(n),
    Err(message) => print(\"no: {message}\"),
  }
}
";
    let wanted = "\
Some(2)
None
Ok(1)
Err(\"too small\")
Some(Some(\"deep\"))
Some(())
Ok(())
five
no: too small
";
    assert_eq!(output(source), wanted);
}

/// The program's own `to_string` is used wherever the value becomes text.
#[test]
fn own_text() {
    let source = "
struct Money { cents: Int }
struct Price { name: String, cost: Money }
enum Mood { Good, Bad(String) }

fn to_string(money: Money) -> String {
  \"{money.cents / 100}.{money.cents % 100 / 10}{money.cents % 10} zł\"
}

fn to_string(mood: Mood) -> String {
  match mood {
    Good => \":)\",
    Bad(why) => \":( because of {why}\",
  }
}

fn main() {
  let price = Money { cents: 1250 }
  print(price)
  print(\"pay {price} now\")
  print(Price { name: \"tea\", cost: price })
  print(Some(price))
  print(price.to_string() + \"!\")
  print(Good)
  print(Some(Bad(\"rain\")))
  print(\"{Bad(\"snow\")}\")
}
";
    let wanted = "\
12.50 zł
pay 12.50 zł now
Price { name: \"tea\", cost: 12.50 zł }
Some(12.50 zł)
12.50 zł!
:)
Some(:( because of rain)
:( because of snow
";
    assert_eq!(output(source), wanted);
}

/// A list that is far deeper than any call stack could follow with one call
/// for each step. It is built and taken apart in loops.
#[test]
fn recursive_types() {
    let source = "
enum List { End, Node(Int, List) }

fn main() {
  var list = End
  for i in 0..100000 { list = Node(i, list) }
  var sum = 0
  var rest = list
  while true {
    match rest {
      End => break,
      Node(value, next) => {
        sum += value
        rest = next
      }
    }
  }
  print(sum)
}
";
    assert_eq!(output(source), "4999950000\n");
}

/// `==` looks at the contents, through arrays, structs and variants.
#[test]
fn equality_of_values_with_parts() {
    let source = r#"
struct Point { x: Int, y: Float, name: String, nothing: Unit }
struct Line { from: Point, to: Point, tags: Array<String> }
enum Shape { Dot, Circle(Point, Float), Pair(Shape, Shape), Empty(Unit), Text(String) }

fn point(x: Int, y: Float) -> Point { Point { x: x, y: y, name: "p{x}", nothing: () } }

fn main() {
  let a = point(1, 2.0)
  let b = point(1, 2.0)
  let c = point(1, 2.5)
  print([a == b, a != b, a == c, a != c, a == a])
  print([[1, 2] == [1, 2], [1, 2] == [1, 2, 3], [1, 2] != [2, 1]])
  let none: Array<Int> = []
  print([none == [], [[1], []] == [[1], []], [[1], []] == [[1], [2]]])
  print([[(), ()] == [(), ()], [()] == [(), ()]])
  let nan = 0.0 / 0.0
  print([[nan] == [nan], point(1, nan) == point(1, nan), Some(nan) == Some(nan)])
  print([Some(1) == Some(1), Some(1) == None, None == Some(1), Some(1) != Some(2)])
  let ok: Result<Int, String> = Ok(1)
  let bad: Result<Int, String> = Err("x")
  print([ok == Ok(1), ok == bad, bad == Err("x"), bad == Err("y")])
  print([Dot == Dot, Dot == Empty(()), Empty(()) == Empty(()), Text("a") == Text("a"), Text("a") == Text("b")])
  let big = Pair(Circle(a, 1.0), Pair(Dot, Text("deep")))
  print([big == Pair(Circle(b, 1.0), Pair(Dot, Text("deep"))), big == Pair(Circle(c, 1.0), Pair(Dot, Text("deep"))), big != Pair(Circle(b, 1.0), Pair(Dot, Text("deeper")))])
  let l1 = Line { from: a, to: c, tags: ["x", "y"] }
  var l2 = l1
  print(l1 == l2)
  l2.tags.push("z")
  print([l1 == l2, l1 != l2])
  print([[Some([a])] == [Some([b])], [Some([a])] == [Some([c])]])
  var xs = [1, 2, 3]
  print(xs == { xs.push(4)
    xs })
  print([xs] == [[1, 2, 3, 4]])
}
"#;
    let wanted = "\
[true, false, false, true, true]
[true, false, true]
[true, true, false]
[true, false]
[false, false, false]
[true, false, false, true]
[true, false, true, false]
[true, false, true, true, false]
[true, false, true]
true
[false, true]
[true, false]
false
true
";
    assert_eq!(output(source), wanted);
}
