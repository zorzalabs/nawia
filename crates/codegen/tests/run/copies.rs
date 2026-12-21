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

/// A closure and the code around it hold the same variable, so a change
/// through the closure copies nothing. Only another holder of the value does.
#[test]
fn a_closure_changes_its_variable_in_place() {
    let code = "
fn main() {
  var xs = fill(1000)
  let add = fn(n: Int) { xs.push(n) }
  for i in 0..100 { add(i) }
  xs[0] = 5
  print(xs.length())
  let kept = xs
  add(1)
  add(2)
  print(kept.length() + xs.length())
}
";
    // Once, when `kept` holds the 1100 items too.
    assert_eq!(copied_with_fill(code), 1100);
}

/// A closure that only reads a value holds it without a copy.
#[test]
fn a_closure_reads_what_it_holds() {
    let code = "
fn main() {
  let xs = fill(100000)
  var sum = 0
  for i in 0..1000 {
    let at = fn(k: Int) -> Int { xs[k] + xs.length() }
    sum += at(i)
  }
  print(sum)
}
";
    assert_eq!(copied_with_fill(code), 0);
}

/// `map`, `filter`, `slice` and `concat` make a new array, which nobody else
/// holds. Changing it copies nothing, and the old one stays as it was.
#[test]
fn methods_that_make_a_new_array() {
    let code = "
fn main() {
  let xs = fill(1000)
  var doubled = xs.map(fn(x) { x * 2 })
  var even = xs.filter(fn(x) { x % 2 == 0 })
  var part = xs.slice(10, 500)
  var both = xs.concat(part)
  for i in 0..100 {
    doubled.push(i)
    even[i] = 1
    part[i] += 1
    both.push(i)
  }
  print(xs.fold(0, fn(sum, x) { sum + x }))
  print(doubled.length() + even.length() + part.length() + both.length())
}
";
    assert_eq!(copied_with_fill(code), 0);
}

/// The rows of a new grid are still the rows of the old one. The first change
/// of a row copies that row, and nothing else.
#[test]
fn rows_that_two_grids_hold() {
    let code = "
fn main() {
  let grid = [fill(1000), fill(1000), fill(1000)]
  var part = grid.slice(0, 2)
  part[0][0] = 5
  part[0][1] = 5
  var same = grid.map(fn(row) { row })
  same[2].push(1)
  same[2].push(2)
  var kept = grid.filter(fn(row) { row.length() > 0 }).concat(grid)
  kept[1][0] = 7
  print(grid[0][0] + grid[2].length() + grid[1][0])
}
";
    assert_eq!(copied_with_fill(code), 3000);
}

// Walking over an array holds it only while the walk lasts. A change after
// the walk has to work in place, or a loop that walks and then pushes copies
// the whole array in every round.

/// Walks over two arrays and then pushes to each, this many times.
fn walk_then_push(rounds: u32) -> String {
    format!(
        "
fn main() {{
  var xs: Array<Int> = []
  var ys: Array<Int> = []
  var sum = 0
  let add = fn(y: Int) {{ sum += y }}
  for round in 0..{rounds} {{
    for x in xs {{ sum += x }}
    xs.push(round)
    ys.each(add)
    ys.push(round)
  }}
  print(sum)
  print(xs.length() + ys.length())
}}
"
    )
}

#[test]
fn a_push_after_a_walk_copies_nothing() {
    assert_eq!(copied(&walk_then_push(300)), 0);
}

/// One copy of each array in each round would be about 100 million items.
/// Only the compiled program runs here: the interpreter would take too long
/// for a normal test run.
#[test]
fn ten_thousand_pushes_after_walks_copy_nothing() {
    let (seen, count) = engine::copied_compiled(&walk_then_push(10_000));
    assert_eq!(seen.output, "333233340000\n20000\n");
    assert_eq!(count, 0);
}

/// The same for the other methods that call a function, for parts of a
/// variable, and for a function that comes from somewhere else.
#[test]
fn a_change_after_a_method_that_calls_a_function_copies_nothing() {
    let code = "
struct Team { scores: Array<Int> }

fn is_big(x: Int) -> Bool { x > 100 }

fn main() {
  var team = Team { scores: fill(50) }
  var grid = [fill(50), fill(50)]
  var rows = [fill(50), fill(50)]
  var sum = 0
  for round in 0..200 {
    sum += team.scores.map(fn(x) { x + 1 }).length()
    sum += team.scores.filter(is_big).length()
    sum += team.scores.fold(0, fn(so_far, x) { so_far + x })
    if team.scores.any(is_big) { sum += 1 }
    if team.scores.all(is_big) { sum += 1 }
    sum += team.scores.find(is_big).unwrap_or(0)
    team.scores.push(round)
    team.scores[0] = round
    for x in grid[1] { sum += x }
    grid[1].push(round)
    for row in rows { sum += row.length() }
    rows[0].push(round)
  }
  print(sum)
  print(team.scores.length() + rows[0].length() + grid[1].length())
}
";
    assert_eq!(copied_with_fill(code), 0);
}

/// A walk still keeps what it started with if its own code changes the
/// variable, and then the change needs a copy.
#[test]
fn a_change_during_a_walk_still_copies() {
    let source = body!(
        "  var xs = [1, 2, 3]
  for x in xs {
    xs.push(x * 10)
    xs[0] = 0
  }
  print(xs)
  var ys = [1, 2, 3]
  let grow = fn(y: Int) { ys.push(y * 10) }
  ys.each(grow)
  ys.each(fn(y) { ys[0] += y })
  print(ys)
  var zs = [1, 2, 3]
  let more = fn() { zs.push(4) }
  for z in zs {
    more()
    print(z)
  }
  print(zs)
  var ws = [1, 2]
  let sum = ws.fold({
    ws.push(3)
    0
  }, fn(so_far, w) { so_far + w })
  print(sum)
  print(ws.contains({
    ws[0] = 9
    1
  }))"
    );
    let wanted =
        "[0, 2, 3, 10, 20, 30]\n[67, 2, 3, 10, 20, 30]\n1\n2\n3\n[1, 2, 3, 4, 4, 4]\n3\ntrue\n";
    assert_eq!(output(source), wanted);
    // Each walk that is changed copies its array once: 3, 3, 6, 3, 2 and 3
    // items.
    assert_eq!(copied(source), 20);
}

/// An item of a walk that leaves the function is still an item of the array.
#[test]
fn an_item_that_a_walk_gives_away_is_still_in_the_array() {
    let source = "
fn first_row(grid: Array<Array<Int>>) -> Array<Int> {
  for row in grid { return row }
  []
}

fn last_row(grid: Array<Array<Int>>) -> Array<Int> {
  var last: Array<Int> = []
  for row in grid { last = row }
  last
}

fn main() {
  let grid = [[1, 2], [3, 4]]
  var first = first_row(grid)
  first[0] = 9
  var last = last_row(grid)
  last[0] = 9
  var rows: Array<Array<Int>> = []
  var held: Array<fn() -> Array<Int>> = []
  for row in grid {
    rows.push(row)
    held.push(fn() { row })
  }
  rows[0].push(5)
  var mine = held[1]()
  mine.push(6)
  print(grid)
  print([first, last, rows[0], mine])
}
";
    let wanted = "[[1, 2], [3, 4]]\n[[9, 2], [9, 4], [1, 2, 5], [3, 4, 6]]\n";
    assert_eq!(output(source), wanted);
}

// A function that only looks at its array holds it just while it runs. A
// change after the call has to work in place, or a loop that calls and then
// pushes copies the whole array in every round.

/// Passes arrays to functions and then pushes to them, this many times.
fn call_then_push(rounds: u32) -> String {
    format!(
        "
struct Team {{ scores: Array<Int> }}

fn total(xs: Array<Int>) -> Int {{
  var sum = 0
  for x in xs {{ sum += x }}
  sum
}}

fn newest(xs: Array<Int>) -> Int {{
  if xs.is_empty() {{ 0 }} else {{ xs[xs.length() - 1] }}
}}

fn through(xs: Array<Int>) -> Int {{ newest(xs) + xs.length() }}

fn size(team: Team) -> Int {{ team.scores.length() }}

fn main() {{
  var xs: Array<Int> = []
  var team = Team {{ scores: [] }}
  var grid: Array<Array<Int>> = [[], []]
  var sum = 0
  for round in 0..{rounds} {{
    sum += newest(xs) + through(xs)
    xs.push(round)
    sum += xs.through()
    sum += size(team) + newest(team.scores)
    team.scores.push(round)
    sum += newest(grid[1])
    grid[1].push(round)
  }}
  sum += total(xs)
  print(sum)
  print(xs.length() + team.scores.length() + grid[1].length())
}}
"
    )
}

/// What `call_then_push` prints.
fn call_then_push_output(rounds: i64) -> String {
    let mut sum = 0;
    for round in 0..rounds {
        let newest = (round - 1).max(0);
        sum += newest + (newest + round);
        sum += round + (round + 1);
        sum += round + newest;
        sum += newest;
    }
    sum += (0..rounds).sum::<i64>();
    format!("{sum}\n{}\n", 3 * rounds)
}

#[test]
fn a_push_after_a_call_copies_nothing() {
    let source = call_then_push(300);
    assert_eq!(output(&source), call_then_push_output(300));
    assert_eq!(copied(&source), 0);
}

/// One copy of each array in each round would be about 150 million items.
/// Only the compiled program runs here, as for the walks.
#[test]
fn ten_thousand_pushes_after_calls_copy_nothing() {
    let (seen, count) = engine::copied_compiled(&call_then_push(10_000));
    assert_eq!(seen.output, call_then_push_output(10_000));
    assert_eq!(count, 0);
}

/// A function that keeps its array somewhere, or gives it back, makes a
/// second place that holds it. Then a change on either side needs a copy.
#[test]
fn an_array_that_a_function_keeps_is_still_shared() {
    let source = "
struct Holder { items: Array<Int> }

fn same(xs: Array<Int>) -> Array<Int> { xs }

fn pick(xs: Array<Int>, other: Array<Int>, first: Bool) -> Array<Int> {
  if first { return xs }
  other
}

fn through(xs: Array<Int>) -> Array<Int> { same(xs) }

fn copy(xs: Array<Int>) -> Array<Int> {
  let mine = xs
  mine
}

fn by_name(xs: Array<Int>) -> Array<Int> {
  match xs {
    ys => ys,
  }
}

fn hold(xs: Array<Int>) -> Holder { Holder { items: xs } }

fn wrap(xs: Array<Int>) -> Option<Array<Int>> { Some(xs) }

fn later(xs: Array<Int>) -> fn() -> Array<Int> { fn() { xs } }

fn row(grid: Array<Array<Int>>) -> Array<Int> { grid[0] }

fn inside(holder: Holder) -> Array<Int> { holder.items }

fn main() {
  var xs = [1, 2, 3]
  var a = same(xs)
  a.push(10)
  var b = pick(xs, [0], true)
  b.push(11)
  var c = pick([0], xs, false)
  c.push(12)
  var d = through(xs)
  d.push(13)
  var e = copy(xs)
  e.push(14)
  var f = by_name(xs)
  f.push(15)
  var g = hold(xs)
  g.items.push(16)
  var h = wrap(xs).unwrap_or([])
  h.push(17)
  let get = later(xs)
  var i = get()
  i.push(18)
  print(xs)
  print([a, b, c, d, e, f, g.items, h, i])

  let kept = [same(xs), copy(xs), hold(xs).items, later(xs)()]
  xs.push(4)
  xs[0] = 0
  print(xs)
  print(kept)

  var grid = [[1], [2]]
  var first = row(grid)
  first.push(5)
  let old = row(grid)
  grid[0].push(6)
  var holder = Holder { items: [7] }
  var items = inside(holder)
  items.push(8)
  let before = inside(holder)
  holder.items.push(9)
  print([grid[0], first, old, holder.items, items, before])
}
";
    let wanted = "[1, 2, 3]
[[1, 2, 3, 10], [1, 2, 3, 11], [1, 2, 3, 12], [1, 2, 3, 13], [1, 2, 3, 14], [1, 2, 3, 15], \
[1, 2, 3, 16], [1, 2, 3, 17], [1, 2, 3, 18]]
[0, 2, 3, 4]
[[1, 2, 3], [1, 2, 3], [1, 2, 3], [1, 2, 3]]
[[1, 6], [1, 5], [1], [7, 9], [7, 8], [7]]
";
    assert_eq!(output(source), wanted);
}

/// A function keeps the array that it got if something changes the
/// caller's variable while it runs: an argument further to the right, or a
/// closure that shares the variable.
#[test]
fn a_change_during_a_call_still_copies() {
    let source = "
fn sum_with(xs: Array<Int>, extra: Int) -> Int {
  var sum = extra
  for x in xs { sum += x }
  sum
}

fn run(xs: Array<Int>, change: fn()) -> Int {
  change()
  var sum = 0
  for x in xs { sum += x }
  sum
}

fn main() {
  var xs = [1, 2, 3]
  print(sum_with(xs, {
    xs.push(4)
    xs[0] = 10
    0
  }))
  print(xs)
  var ys = [1, 2]
  let grow = fn() { ys.push(3) }
  print(run(ys, grow))
  print(run(ys, fn() { ys[0] = 5 }))
  print(ys)
}
";
    assert_eq!(output(source), "6\n[10, 2, 3, 4]\n3\n6\n[5, 2, 3]\n");
    // One copy for each call: 3, 2 and 3 items.
    assert_eq!(copied(source), 8);
}

// Maps. The rows about maps in the table in `docs/DESIGN.md` §6.

const FILL_MAP: &str = "
fn fill_map(length: Int) -> Map<Int, Int> {
  var map: Map<Int, Int> = [:]
  for i in 0..length { map[i] = i }
  map
}
";

fn copied_with_map(code: &str) -> u64 {
    copied(&format!("{FILL_MAP}{code}"))
}

#[test]
fn passing_a_map_around() {
    let code = "
fn read(map: Map<Int, Int>, i: Int) -> Int { map[i] + map.length() }
fn same(map: Map<Int, Int>) -> Map<Int, Int> { map }

fn main() {
  let map = fill_map(100000)
  var sum = 0
  for i in 0..1000 {
    var other = same(map)
    sum += read(other, i) + other.get(i).unwrap_or(0)
    other = map
    sum += other.keys().length()
  }
  print(sum)
}
";
    assert_eq!(copied_with_map(code), 0);
}

#[test]
fn adding_to_a_map_that_nobody_else_sees() {
    let code = "
fn main() {
  var map = fill_map(100000)
  for i in 0..100000 { map.remove(i * 2) }
  map[-1] = 0
  print(map.length())
}
";
    assert_eq!(copied_with_map(code), 0);
}

#[test]
fn sharing_a_map_once_and_changing_it_many_times() {
    let code = "
fn main() {
  let map = fill_map(100000)
  var other = map
  for i in 0..1000 {
    other[i] = 0
    other.remove(i + 50000)
  }
  print(map[5] + other[5] + other.length())
}
";
    assert_eq!(copied_with_map(code), 100_000);
}

#[test]
fn changing_one_value_of_a_shared_map_of_maps() {
    let code = "
fn main() {
  var grid: Map<Int, Map<Int, Int>> = [:]
  for i in 0..300 { grid[i] = fill_map(300) }
  let before = grid
  grid[150][150] = -1
  print(before[150][150] + grid[150][150])
}
";
    // Smaller than the grid of arrays: the engine of the tests has room
    // for less, and a map takes more room than an array.
    assert_eq!(copied_with_map(code), 600);
}

fn walk_then_add(rounds: u32) -> String {
    format!(
        "
fn total(map: Map<Int, Int>) -> Int {{
  var sum = 0
  for value in map.values() {{ sum += value }}
  sum
}}

fn main() {{
  var map: Map<Int, Int> = [0: 0]
  var sum = 0
  for i in 1..{rounds} {{
    sum += total(map)
    for (key, value) in map.entries() {{ sum += key }}
    map.each(fn(key, value) {{ sum += value }})
    sum += map.keys().length()
    map[i] = i
  }}
  print([sum, map.length()])
}}
"
    )
}

#[test]
fn adding_after_a_walk_or_a_call_copies_nothing() {
    let source = walk_then_add(100);
    assert_eq!(output(&source), "[490050, 100]\n");
    assert_eq!(copied(&source), 0);
}

#[test]
fn a_change_of_a_map_during_its_walk_still_copies() {
    let source = "
fn main() {
  var map = [1: 1, 2: 2]
  map.each(fn(key, value) { map[key + 10] = value })
  print(map)
}
";
    assert_eq!(output(source), "[1: 1, 2: 2, 11: 1, 12: 2]\n");
    // The map is copied once, at the first change. The walk goes on over the
    // old one.
    assert_eq!(copied(source), 2);
}
