//! Every value acts as if it was copied. Wrong results and needless copies are
//! two different bugs, and the second kind is found only by counting.

use crate::engine::{self, output};

/// How many items a compiled program copied. For the programs here, that is
/// exactly what the interpreter copies.
fn copied(source: &str) -> u64 {
    let (compiled, interpreted) = engine::copied(source);
    assert_eq!(compiled, interpreted, "{source}");
    compiled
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

// The table in `docs/DESIGN.md` §6. The numbers have to be exactly these.

const FILL: &str = "
fn fill(length: Int) -> Array<Int> {
  var xs: Array<Int> = []
  for i in 0..length { xs.push(i) }
  xs
}
";

fn copied_with_fill(code: &str) -> u64 {
    copied(&format!("{FILL}{code}"))
}

#[test]
fn passing_an_array_around() {
    let code = "
fn read(xs: Array<Int>, i: Int) -> Int { xs[i] + xs.length() }

fn main() {
  let xs = fill(100000)
  var sum = 0
  for i in 0..1000 {
    let same = xs
    var again = same
    sum += read(again, i)
    again = xs
    sum += again[0]
  }
  print(sum)
}
";
    assert_eq!(copied_with_fill(code), 0);
}

#[test]
fn passing_a_struct_around() {
    let code = "
struct Inside { xs: Array<Int>, name: String }
struct Big { a: Int, b: Int, c: Inside, d: Float, e: String }

fn read(big: Big, i: Int) -> Int { big.c.xs[i] + big.a }
fn same(big: Big) -> Big { big }

fn main() {
  let big = Big { a: 1, b: 2, c: Inside { xs: fill(100000), name: \"x\" }, d: 0.5, e: \"y\" }
  var sum = 0
  for i in 0..1000 {
    var other = same(big)
    sum += read(other, i)
    other = same(other)
    let inside = other.c
    sum += inside.xs[0] + other.b
  }
  print(sum)
}
";
    assert_eq!(copied_with_fill(code), 0);
}

#[test]
fn pushing_to_an_array_that_nobody_else_sees() {
    assert_eq!(
        copied_with_fill("fn main() { print(fill(100000).length()) }"),
        0
    );
}

#[test]
fn sharing_once_and_changing_many_times() {
    let code = "
fn main() {
  let xs = fill(100000)
  var ys = xs
  for i in 0..1000 { ys[i] = 0 }
  print(xs[5] + ys[5])
}
";
    assert_eq!(copied_with_fill(code), 100_000);
}

#[test]
fn changing_one_row_of_a_shared_grid() {
    let code = "
fn main() {
  var grid: Array<Array<Int>> = []
  for _ in 0..1000 { grid.push(fill(1000)) }
  let before = grid
  grid[500][500] = 0
  grid[500][501] = 0
  print(before[500][500] + grid[500][500])
}
";
    assert_eq!(copied_with_fill(code), 2000);
}

/// Methods that change an array work on the variable itself.
#[test]
fn methods_in_place() {
    let code = "
struct Bag { items: Array<Array<Int>> }

fn main() {
  var bag = Bag { items: [fill(1000), []] }
  bag.items[0].push(5)
  bag.items[0].insert(0, 6)
  bag.items[0].remove(1)
  let last = bag.items[0].pop()
  print(last)
  let shared = bag
  bag.items[0].clear()
  print(shared.items[0].length())
}
";
    // Only the struct with one field and the outer array with two items.
    assert_eq!(copied_with_fill(code), 3);
}
