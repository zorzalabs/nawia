//! Every value acts as if it was copied. Wrong results and needless copies are
//! two different bugs, and the second kind is found only by counting.

use crate::{output, run_source};

/// How many items a program copied.
fn copied(source: &str) -> u64 {
    run_source(source).copied
}

#[test]
fn a_change_is_never_seen_elsewhere() {
    let source = "
struct Inner { xs: Array<Int> }
struct Outer { inner: Inner, rows: Array<Array<Int>> }
enum Box { Full(Outer), Nothing }

fn changed(outer: Outer) -> Outer {
  var mine = outer
  mine.inner.xs[0] = 100
  mine.rows[1][1] = 100
  mine
}

fn main() {
  var first = Outer { inner: Inner { xs: [1, 2] }, rows: [[1], [2, 3]] }
  var second = first
  second.inner.xs[1] = 20
  let third = changed(second)
  first.rows[0] = []
  let boxed = Full(first)
  first.rows[1][0] = 50
  var row = first.rows[1]
  row[0] = 60
  print(first)
  print(second)
  print(third)
  match boxed {
    Full(inside) => {
      var inside2 = inside
      inside2.inner.xs[0] = 70
      print(inside2.inner)
    }
    Nothing => { }
  }
  print(boxed)
  print(row)
}
";
    let wanted = "\
Outer { inner: Inner { xs: [1, 2] }, rows: [[], [50, 3]] }
Outer { inner: Inner { xs: [1, 20] }, rows: [[1], [2, 3]] }
Outer { inner: Inner { xs: [100, 20] }, rows: [[1], [2, 100]] }
Inner { xs: [70, 2] }
Full(Outer { inner: Inner { xs: [1, 2] }, rows: [[], [2, 3]] })
[60, 3]
";
    assert_eq!(output(source), wanted);
}

/// The same array in two places of one value.
#[test]
fn a_value_in_itself() {
    let source = body!(
        "  var row = [0, 0]
  var grid = [row, row]
  grid[0][0] = 1
  row[1] = 2
  grid[1] = grid[0]
  grid[1][1] = 3
  print(grid)
  print(row)"
    );
    assert_eq!(output(source), "[[1, 0], [1, 3]]\n[0, 2]\n");
}

#[test]
fn a_change_of_a_part_that_nobody_else_sees_copies_nothing() {
    let source = "
struct Point { x: Int, y: Int }
struct Player { at: Point, scores: Array<Int> }

fn main() {
  var player = Player { at: Point { x: 0, y: 0 }, scores: [1, 2, 3] }
  for i in 0..1000 {
    player.at.x += i
    player.scores[i % 3] = player.scores[0] + player.at.y
  }
  print(player)
}
";
    assert_eq!(copied(source), 0);
}

#[test]
fn taking_turns_copies_each_time_both_see_it() {
    let source = body!(
        "  var a = [1, 2, 3]
  let b = a
  a[0] = 5
  let c = a
  a[0] = 6
  a[1] = 7
  print([a, b, c])"
    );
    assert_eq!(copied(source), 6);
}
