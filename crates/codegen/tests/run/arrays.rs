//! Arrays: items, loops, and the methods that change them.

use crate::engine::{both, output, panic_message};

#[test]
fn items_and_loops() {
    let source = "
struct Point { x: Int, y: Int }

let primes = [2, 3, 5, 7]

fn main() {
  let empty: Array<Int> = []
  print(empty)
  print(primes)
  print(primes[0] + primes[3])
  print([1.5, -0.0])
  print([\"a\", \"b \\\"c\\\"\"])
  print([true, false])
  print([(), ()])
  print([[1], [], [2, 3]])
  print([Point { x: 1, y: 2 }])
  print([Some(1), None])
  print(primes.length())
  print(empty.is_empty())
  print([()].length())
  for p in primes { print(p * p) }
  for _ in [1, 2] { print(\"again\") }
  for word in [\"x\", \"y\"] { print(word + word) }
  for nothing in [(), ()] { print(nothing) }
  for row in [[1, 2], [3]] {
    for n in row {
      if n == 2 { continue }
      print(n)
    }
  }
  for n in primes {
    if n > 3 { break }
    print(n)
  }
  var total = 0
  for i in 0..primes.length() { total += primes[i] }
  print(total)
}
";
    let wanted = "\
[]
[2, 3, 5, 7]
9
[1.5, -0.0]
[\"a\", \"b \\\"c\\\"\"]
[true, false]
[(), ()]
[[1], [], [2, 3]]
[Point { x: 1, y: 2 }]
[Some(1), None]
4
true
1
4
9
25
49
again
again
xx
yy
()
()
1
3
2
3
17
";
    assert_eq!(output(source), wanted);
}

#[test]
fn changing_in_place() {
    let source = "
struct Bag { items: Array<String>, counts: Array<Array<Int>> }

fn main() {
  var xs: Array<Int> = []
  for i in 0..20 { xs.push(i * i) }
  print(xs)
  print(xs.pop())
  print(xs.length())
  xs.insert(0, -1)
  xs.insert(xs.length(), 1000)
  xs.insert(5, 55)
  print(xs)
  xs.remove(0)
  xs.remove(xs.length() - 1)
  xs.remove(4)
  print(xs)
  xs[3] = 33
  xs[4] += 100
  xs[5] *= xs[6]
  print(xs)
  xs.clear()
  print(xs)
  print(xs.pop())
  xs.push(1)
  print(xs)

  var bag = Bag { items: [\"a\"], counts: [[1], []] }
  bag.items.push(\"b\")
  bag.counts[1].push(7)
  bag.counts[0][0] -= 5
  bag.counts.push([9, 9])
  bag.items[0] += \"!\"
  print(bag)
  print(bag.counts[2].pop())
  bag.counts[0].clear()
  bag.items = []
  print(bag)

  var units = [()]
  units.push(())
  units[0] = ()
  print(units.pop())
  units.insert(1, ())
  units.remove(0)
  print(units)

  var long: Array<Int> = []
  for i in 0..100000 { long.push(i) }
  var sum = 0
  for n in long { sum += n }
  print(sum)
  while long.length() > 3 { let _ = long.pop() }
  print(long)
}
";
    let wanted = "\
[0, 1, 4, 9, 16, 25, 36, 49, 64, 81, 100, 121, 144, 169, 196, 225, 256, 289, 324, 361]
Some(361)
19
[-1, 0, 1, 4, 9, 55, 16, 25, 36, 49, 64, 81, 100, 121, 144, 169, 196, 225, 256, 289, 324, 1000]
[0, 1, 4, 9, 16, 25, 36, 49, 64, 81, 100, 121, 144, 169, 196, 225, 256, 289, 324]
[0, 1, 4, 33, 116, 900, 36, 49, 64, 81, 100, 121, 144, 169, 196, 225, 256, 289, 324]
[]
None
[1]
Bag { items: [\"a!\", \"b\"], counts: [[-4], [7], [9, 9]] }
Some(9)
Bag { items: [], counts: [[], [7], [9]] }
Some(())
[()]
4999950000
[0, 1, 2]
";
    assert_eq!(output(source), wanted);
}

/// A loop walks the array as it was when the loop started.
#[test]
fn a_loop_keeps_its_array() {
    let source = body!(
        "  var xs = [1, 2, 3]
  for x in xs {
    xs.push(x * 10)
    xs[0] = 100
  }
  print(xs)
  var grid = [[1], [2]]
  for row in grid {
    grid[0].push(row[0])
    grid[1][0] = 9
    print(row)
  }
  print(grid)"
    );
    assert_eq!(
        output(source),
        "[100, 2, 3, 10, 20, 30]\n[1]\n[2]\n[[1, 1, 2], [9]]\n"
    );
}

/// A value that is looked up first stays what it was, whatever runs after it.
#[test]
fn the_order_of_things() {
    let source = "
fn change(xs: Array<Int>) -> Array<Int> {
  var mine = xs
  mine[0] = -1
  mine
}

fn main() {
  var xs = [1, 2, 3]
  print(xs[{ xs[0] = 50
    0 }])
  print(xs[0] + { xs[0] = 7
    xs[0] })
  xs[{ xs = [4, 5, 6, 7]
    3 }] = xs[0] * 100
  print(xs)
  xs[0] += { xs[0] = 1000
    1 }
  print(xs)
  print(change(xs))
  print(xs)
  var grid = [[0, 0], [0, 0]]
  grid[{ print(\"first\")
    1 }][{ print(\"second\")
    0 }] = { print(\"third\")
    5 }
  print(grid)
}
";
    let wanted = "\
1
57
[4, 5, 6, 400]
[5, 5, 6, 400]
[-1, 5, 6, 400]
[5, 5, 6, 400]
first
second
third
[[0, 0], [5, 0]]
";
    assert_eq!(output(source), wanted);
}

#[test]
fn an_index_that_is_not_there() {
    for code in [
        "  let xs: Array<Int> = []\n  print(xs[0])",
        "  let xs = [1]\n  print(xs[1])",
        "  let xs = [1, 2, 3]\n  print(xs[3])",
        "  let xs = [1, 2, 3]\n  print(xs[-1])",
        "  let xs = [1, 2, 3]\n  print(xs[9223372036854775807])",
        "  let xs = [[1], [2]]\n  print(xs[1][1])",
        "  var xs = [1, 2, 3]\n  xs[3] = 0",
        "  var xs = [1]\n  xs[-9223372036854775807] += 1",
        "  var xs = [[1], []]\n  xs[1][0] = 5",
        "  var xs = [[1], []]\n  xs[2][0] = 5",
        "  var xs = [[1], []]\n  xs[2].push(5)",
        "  var xs: Array<Int> = []\n  xs.remove(0)",
        "  var xs = [1]\n  xs.remove(1)",
        "  var xs = [1, 2]\n  xs.remove(-3)",
        "  var xs: Array<Int> = []\n  xs.insert(1, 5)",
        "  var xs = [1]\n  xs.insert(2, 5)",
        "  var xs = [1, 2, 3]\n  xs.insert(-1, 5)",
        "  var xs = [(), ()]\n  xs[2] = ()",
    ] {
        let message = panic_message(body!(code));
        assert!(message.contains("index"), "{message}");
    }
}

/// The value on the right is worked out before the check of the index.
#[test]
fn the_check_comes_last() {
    let seen = both(body!(
        "  var xs = [1]\n  xs[5] = { print(\"value\")\n    2 }"
    ));
    assert_eq!((seen.output.as_str(), seen.code), ("value\n", 101));
}

/// About 500 MB of arrays, far more than the limit that the engine has in
/// these tests. It has to free them on the way.
#[test]
fn garbage() {
    let source = body!(
        "  var kept: Array<Array<Int>> = []
  var sum = 0
  for round in 0..3000 {
    var big: Array<Int> = []
    for i in 0..10000 { big.push(i) }
    sum += big[round]
    if round % 1000 == 0 { kept.push(big) }
  }
  print(sum)
  print(kept.length())"
    );
    assert_eq!(output(source), "4498500\n3\n");
}

/// A program that holds more than the test engine has room for is reported
/// as too big, not as a failure of the backend.
#[test]
fn too_big_for_the_test_engine() {
    let source = body!(
        "  var big: Array<Int> = []
  for i in 0..6000000 { big.push(i) }
  print(big.length())"
    );
    assert!(crate::engine::try_both(source).is_err());
}

/// The methods that only look at their array.
#[test]
fn methods_that_read() {
    let source = r#"
struct Point { x: Int, tags: Array<String> }
enum Shape { Dot, Box(Array<Int>) }

fn double(n: Int) -> Int { n * 2 }
fn is_even(n: Int) -> Bool { n % 2 == 0 }

fn main() {
  let xs = [3, 1, 4, 1, 5, 9, 2, 6]
  let none: Array<Int> = []
  print([xs.get(0), xs.get(7), xs.get(8), xs.get(-1), none.get(0)])
  print([xs.first(), xs.last(), none.first(), none.last()])
  print(xs.map(double))
  print(xs.map(fn(n) { "{n}!" }))
  print(xs.map(fn(n) { [n, n] }).map(fn(pair) { pair.length() }))
  print(none.map(double))
  print(xs.filter(is_even))
  print(xs.filter(fn(n) { n > 100 }))
  print(none.filter(is_even))
  var seen: Array<Int> = []
  xs.each(fn(n) { seen.push(n * 10) })
  print(seen)
  xs.each(print)
  print(xs.fold(0, fn(sum, n) { sum + n }))
  print(xs.fold("", fn(text, n) { "{text}{n}" }))
  print(xs.fold(none, fn(all, n) { all.concat([n, n]) }))
  print(none.fold(7, fn(sum, n) { sum + n }))
  print([xs.any(is_even), xs.any(fn(n) { n > 9 }), none.any(is_even)])
  print([xs.all(is_even), xs.all(fn(n) { n > 0 }), none.all(is_even)])
  print([xs.find(is_even), xs.find(fn(n) { n > 9 }), none.find(is_even)])
  print([xs.contains(9), xs.contains(7), none.contains(1)])
  print([["a", "b"].contains("b"), ["a", "b"].contains("ab")])
  print([[[1], [2, 3]].contains([2, 3]), [[1], [2, 3]].contains([3])])
  print([xs.slice(2, 5), xs.slice(0, 8), xs.slice(8, 8), xs.slice(0, 0), none.slice(0, 0)])
  print([xs.concat([7, 7]), none.concat(xs), xs.concat(none), none.concat(none)])
  print([["a", "b", "c"].join(", "), ["a"].join(", "), ["a", "b"].join(""), ["zażółć", "💀"].join(" — ")])
  let words: Array<String> = []
  print("[{words.join("x")}]")

  // Units take no place, but they are counted.
  let units = [(), (), ()]
  print(units.map(fn(u) { u }))
  print(units.map(fn(u) { 1 }))
  print(xs.slice(0, 2).map(fn(n) { () }))
  print([units.contains(()), units.first() == Some(()), units.get(5) == None])
  print(units.filter(fn(u) { true }).length())
  print(units.fold((), fn(a, u) { a }))
  print(units.concat(units).slice(1, 5))
  var calls = 0
  units.each(fn(u) { calls += 1 })
  print(calls)

  // What comes out of an array is a copy.
  var rows = [[1, 2], [3], []]
  var first = rows.first().unwrap_or([])
  first.push(100)
  var got = rows.get(1).unwrap_or([])
  got.push(200)
  var found = rows.find(fn(row) { row.is_empty() }).unwrap_or([0])
  found.push(300)
  var part = rows.slice(0, 2)
  part[0].push(400)
  part[1][0] = 500
  var joined = rows.concat(rows)
  joined[0][0] = 600
  joined[3].push(700)
  var kept = rows.filter(fn(row) { row.length() > 0 })
  kept[0][1] = 800
  var same = rows.map(fn(row) { row })
  same[2].push(900)
  let grown = rows.map(fn(row) {
    var mine = row
    mine.push(0)
    mine
  })
  print([first, got, found])
  print([part, joined, kept, same, grown])
  print(rows)
  rows[0][0] = -1
  print([part, joined, kept, same, grown])
  print(rows)

  // The array is the one from the start, whatever the function does.
  var changing = [1, 2, 3]
  let twice = changing.map(fn(n) {
    changing.push(n)
    changing[0] = 50
    n * 2
  })
  print("{twice} {changing}")
  changing.each(fn(n) { if changing.length() < 20 { changing.push(n) } })
  print(changing.length())
  let total = changing.fold(0, fn(sum, n) {
    changing.clear()
    sum + n
  })
  print("{total} {changing}")

  let points = [Point { x: 1, tags: ["a"] }, Point { x: 2, tags: [] }]
  var moved = points.map(fn(p) {
    var q = p
    q.x += 10
    q.tags.push("moved")
    q
  })
  moved[0].tags.push("first")
  print(points)
  print(moved)
  print(points.filter(fn(p) { p.tags.is_empty() }).map(fn(p) { p.x }))
  print(points.contains(Point { x: 2, tags: [] }))
  let shapes = [Dot, Box([1, 2])]
  print(shapes.map(fn(s) {
    match s {
      Dot => 0,
      Box(sides) => sides.fold(0, fn(a, b) { a + b }),
    }
  }))
  print([shapes.contains(Box([1, 2])), shapes.contains(Box([1])), shapes.find(fn(s) { s != Dot }) == Some(Box([1, 2]))])
  print(xs.map(Some).filter(fn(o) { o.unwrap_or(0) > 4 }))
  print([Some(1), None, Some(3)].map(fn(o) { o.map(double).unwrap_or(-1) }))
}
"#;
    let wanted = "\
[Some(3), Some(6), None, None, None]
[Some(3), Some(6), None, None]
[6, 2, 8, 2, 10, 18, 4, 12]
[\"3!\", \"1!\", \"4!\", \"1!\", \"5!\", \"9!\", \"2!\", \"6!\"]
[2, 2, 2, 2, 2, 2, 2, 2]
[]
[4, 2, 6]
[]
[]
[30, 10, 40, 10, 50, 90, 20, 60]
3
1
4
1
5
9
2
6
31
31415926
[3, 3, 1, 1, 4, 4, 1, 1, 5, 5, 9, 9, 2, 2, 6, 6]
7
[true, false, false]
[false, true, true]
[Some(4), None, None]
[true, false, false]
[true, false]
[true, false]
[[4, 1, 5], [3, 1, 4, 1, 5, 9, 2, 6], [], [], []]
[[3, 1, 4, 1, 5, 9, 2, 6, 7, 7], [3, 1, 4, 1, 5, 9, 2, 6], [3, 1, 4, 1, 5, 9, 2, 6], []]
[\"a, b, c\", \"a\", \"ab\", \"zażółć — 💀\"]
[]
[(), (), ()]
[1, 1, 1]
[(), ()]
[true, true, true]
3
()
[(), (), (), ()]
3
[[1, 2, 100], [3, 200], [300]]
[[[1, 2, 400], [500]], [[600, 2], [3], [], [1, 2, 700], [3], []], [[1, 800], [3]], [[1, 2], [3], [900]], [[1, 2, 0], [3, 0], [0]]]
[[1, 2], [3], []]
[[[1, 2, 400], [500]], [[600, 2], [3], [], [1, 2, 700], [3], []], [[1, 800], [3]], [[1, 2], [3], [900]], [[1, 2, 0], [3, 0], [0]]]
[[-1, 2], [3], []]
[2, 4, 6] [50, 2, 3, 1, 2, 3]
12
122 []
[Point { x: 1, tags: [\"a\"] }, Point { x: 2, tags: [] }]
[Point { x: 11, tags: [\"a\", \"moved\", \"first\"] }, Point { x: 12, tags: [\"moved\"] }]
[2]
true
[0, 3]
[true, false, true]
[Some(5), Some(9), Some(6)]
[2, -1, 6]
";
    assert_eq!(output(source), wanted);
}

#[test]
fn slices_that_do_not_fit() {
    for (code, title, label) in [
        (
            "[1, 2, 3].slice(2, 4)",
            "there is no slice from 2 to 4",
            "the array has 3 items",
        ),
        (
            "[\"a\"].slice(1, 0)",
            "there is no slice from 1 to 0",
            "the array has 1 item\n",
        ),
        (
            "[1].slice(-9223372036854775807, 1)",
            "there is no slice from -9223372036854775807 to 1",
            "the array has 1 item\n",
        ),
        (
            "[1].filter(fn(n) { n > 1 }).slice(0, 1)",
            "there is no slice from 0 to 1",
            "the array is empty",
        ),
    ] {
        let message = panic_message(body!(format!("  print({code})")));
        assert!(
            message.contains(title) && message.contains(label),
            "{message}"
        );
    }
}

/// `panic` can be the function that a method calls. The message shows the
/// call of the method.
#[test]
fn a_method_calls_panic() {
    let message = panic_message(body!(
        "  let words = [\"a\", \"b\"]\n  words.each(print)\n  \
         words.map(fn(word) { word + \"!\" }).each(panic)"
    ));
    assert!(message.contains("panic: a!\n"), "{message}");
    assert!(message.contains("test.nwa:4:3"), "{message}");
}
