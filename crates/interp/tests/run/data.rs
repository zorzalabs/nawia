//! Arrays, structs, enums, `match` and `?`.

use crate::{gives, output};

#[test]
fn reading_parts() {
    let source = "
struct Point { x: Int, y: Int }
struct Line { from: Point, to: Point }

fn main() {
  let line = Line { to: Point { y: 4, x: 3 }, from: Point { x: 1, y: 2 } }
  print(line.to.x * 10 + line.from.y)
  let grid = [[1, 2], [3, 4]]
  print(grid[1][0])
  for row in grid { for cell in row { print(cell) } }
}
";
    assert_eq!(output(source), "32\n3\n1\n2\n3\n4\n");
}

#[test]
fn equality() {
    gives(&[
        ("[1, 2] == [1, 2]", "true"),
        ("[1, 2] == [1]", "false"),
        ("Some(\"a\") == Some(\"a\")", "true"),
        ("Some(1) == None", "false"),
        ("[0.0 / 0.0] == [0.0 / 0.0]", "false"),
    ]);
}

#[test]
fn changing_parts() {
    let source = "
struct Point { x: Int, y: Int }
struct Player { name: String, at: Point, items: Array<String> }

fn main() {
  var player = Player { name: \"Ala\", at: Point { x: 0, y: 0 }, items: [\"map\", \"key\"] }
  player.at.x += 5
  player.at.x *= 2
  player.items[1] = \"lamp\"
  player.name += \"!\"
  print(player)
  var grid = [[0, 0], [0, 0]]
  grid[1][0] = 7
  grid[0] = [1, 2, 3]
  grid[1][0] -= 2
  print(grid)
}
";
    assert_eq!(
        output(source),
        "Player { name: \"Ala!\", at: Point { x: 10, y: 0 }, items: [\"map\", \"lamp\"] }\n\
         [[1, 2, 3], [5, 0]]\n"
    );
}

/// Indexes first, and only once. Then the right side, then the write.
#[test]
fn the_order_of_an_assignment() {
    let source = "
fn say(text: String, n: Int) -> Int {
  print(text)
  n
}

fn main() {
  var grid = [[1, 2], [3, 4]]
  grid[say(\"row\", 1)][say(\"column\", 0)] = say(\"value\", 9)
  grid[say(\"row\", 0)][say(\"column\", 1)] += say(\"value\", 5)
  print(grid)
}
";
    let order = "row\ncolumn\nvalue\n";
    assert_eq!(output(source), format!("{order}{order}[[1, 7], [9, 4]]\n"));
}

#[test]
fn patterns() {
    let source = "
struct Point { x: Int, y: Int }
enum Shape { Circle(Point, Int), Rect(Point, Point), Empty }

fn number(n: Int) -> String {
  match n {
    0 => \"zero\",
    1 | 2 | 3 => \"a few\",
    4..=99 => \"many\",
    n if n < 0 => \"{-n} below\",
    _ => \"too many\",
  }
}

fn shape(s: Shape) -> Int {
  match s {
    Circle(Point { x: 0, .. }, r) => r,
    Circle(Point { x, y: up }, r) => x * 100 + up * 10 + r,
    Rect(Point { x: a, y: _ }, Point { x: _, y: a2 }) => a - a2,
    Empty => -1,
  }
}

fn either(a: Result<Int, Int>) -> Int {
  match a { Ok(n) | Err(n) => n }
}

fn word(text: String, flag: Bool) -> Int {
  match text {
    \"yes\" => 1,
    _ => match flag { true => 2, false => 3 },
  }
}

fn main() {
  for n in [0, 2, 4, 99, 100, -5] { print(number(n)) }
  print(shape(Circle(Point { x: 0, y: 1 }, 7)))
  print(shape(Circle(Point { x: 1, y: 2 }, 3)))
  print(shape(Rect(Point { x: 9, y: 0 }, Point { x: 0, y: 4 })))
  print(shape(Empty))
  print(either(Ok(1)) + either(Err(2)))
  print(word(\"yes\", true) * 100 + word(\"no\", true) * 10 + word(\"\", false))
}
";
    assert_eq!(
        output(source),
        "zero\na few\nmany\nmany\ntoo many\n5 below\n7\n123\n5\n-1\n3\n123\n"
    );
}

#[test]
fn question_mark() {
    let source = "
fn half(n: Int) -> Result<Int, String> {
  if n % 2 == 0 { Ok(n / 2) } else { Err(\"{n} is odd\") }
}

fn quarter(n: Int) -> Result<Int, String> { half(half(n)?) }

fn head(xs: Array<Int>) -> Option<Int> {
  match xs { _ if xs == [] => None, _ => Some(xs[0]) }
}

fn first_text(xs: Array<Int>) -> Option<String> {
  let n = head(xs)?
  Some(\"first: {n}\")
}

fn main() {
  print([quarter(12), quarter(6), quarter(3)])
  print([first_text([5]), first_text([])])
}
";
    assert_eq!(
        output(source),
        "[Ok(3), Err(\"3 is odd\"), Err(\"3 is odd\")]\n[Some(\"first: 5\"), None]\n"
    );
}

/// `for` walks the array as it was when the loop started.
#[test]
fn changing_an_array_in_its_loop() {
    let source = body!(
        "  var xs = [1, 2, 3]
  for x in xs {
    xs[2] = 10
    xs[0] += x
  }
  print(xs)"
    );
    assert_eq!(output(source), "[7, 2, 10]\n");
}

/// Neither building, comparing, printing nor freeing it may use up the stack.
#[test]
fn a_very_long_list_of_variants() {
    let source = "
enum List { End, Node(Int, List) }

fn build(length: Int) -> List {
  var list = End
  for i in 0..length { list = Node(i, list) }
  list
}

fn sum(list: List) -> Int {
  var rest = list
  var sum = 0
  while true {
    match rest {
      End => return sum,
      Node(n, next) => {
        sum += n
        rest = next
      }
    }
  }
}

fn main() {
  print(sum(build(200000)))
  print(build(200000) == build(200000))
  let text = \"{build(200000)}\"
  print(text == \"\")
}
";
    assert_eq!(output(source), "19999900000\ntrue\nfalse\n");
}
