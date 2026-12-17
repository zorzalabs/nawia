//! Snapshots of the trees of correct programs.

use nawia_syntax::{dump, parse};

fn tree(source: &str) -> String {
    let parsed = parse(source);
    assert_eq!(parsed.diagnostics, []);
    dump(&parsed.program)
}

#[test]
fn area() {
    insta::assert_snapshot!(tree(
        "struct Point { x: Float, y: Float }

enum Shape {
  Circle(Point, Float),
  Rect(Point, Point),
}

fn area(s: Shape) -> Float {
  match s {
    Circle(_, r) => 3.14159 * r * r,
    Rect(a, b) => (b.x - a.x) * (b.y - a.y),
  }
}
"
    ));
}

#[test]
fn every_construct() {
    insta::assert_snapshot!(tree(
        r#"/// The highest score.
let max_score: Int = 1_000
let names = ["Ada", "Alan"]

struct Player {
  name: String,
  scores: Map<String, Array<Int>>,
  next: Option<Int>,
}

enum Move { Left, Right, Jump(Int, Float), Say(String) }

fn apply(f: fn(Int) -> Int, n: Int) -> Int { f(n) }

fn nothing() { }

fn main() {
  let player = Player { name: "Ada", scores: ["a": [1, 2], "b": []], next: None }
  var total = -1
  let _ = apply(fn(x) { x * 2 }, 4)
  let empty: Map<String, Int> = [:]
  for i in 0..10 { total += i }
  for i in 1..=3 { if i == 2 { continue } else { break } }
  for (name, scores) in player.scores.entries() {
    total -= scores[0] % 3
  }
  while !(total > 10) || false && true {
    total *= 2
  }
  player.name = "Grace {total + 1}!"
  let text = match total {
    -5..=-1 | 0 => "low",
    n if n > max_score => { return }
    _ => "other",
  }
  match player {
    Player { name: "Ada", next: Some(n), .. } => print(n),
    Player { name, scores, next } => print(name),
  }
  let size = if text == "low" { 1.5 } else if text != "x" { 2e3 } else { 0.0 }
  let first = parse(text)?.first()
  ()
}
"#
    ));
}
