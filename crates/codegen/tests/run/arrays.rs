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
