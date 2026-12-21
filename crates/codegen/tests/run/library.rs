//! The methods of the library give the same in a compiled program as in the
//! interpreter, and both give what the list of cases says.

use crate::engine::output;

#[path = "../../../interp/tests/run/library_cases.rs"]
mod library_cases;

/// All cases in one program, so that only one module has to be compiled.
#[test]
fn every_case() {
    let cases = library_cases::CASES;
    let lines: Vec<String> = cases
        .iter()
        .map(|(code, _)| format!("  print({code})"))
        .collect();
    let found = output(body!(lines.join("\n")));
    let found: Vec<&str> = found.split_terminator('\n').collect();
    assert_eq!(found.len(), cases.len());
    let wrong: Vec<String> = (cases.iter().zip(found))
        .filter(|((_, wanted), found)| wanted != found)
        .map(|((code, wanted), found)| format!("{code}\n  gives  {found}\n  wanted {wanted}"))
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The maths library gives the same digits in both, for many numbers: small
/// and huge ones, both signs, and the special ones.
#[test]
fn the_same_digits_from_the_maths_library() {
    let source = "
fn show(x: Float, y: Float) {
  print(\"{x} {y}: {x.sin()} {x.cos()} {x.tan()} {x.exp()} {x.ln()} {x.pow(y)} {x.atan2(y)}\")
  print(\"{x.floor()} {x.ceil()} {x.round()} {x.trunc()} {x.abs()} {x.sqrt()} {x.is_nan()}\")
  print(\"{x.to_fixed(0)} {x.to_fixed(3)} {y.to_fixed(17)}\")
}

fn main() {
  let special = [0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 2.5, -2.5, 1.0 / 0.0, -1.0 / 0.0, 0.0 / 0.0,
    pi, pi / 2.0, pi / 4.0, 1e-320, 5e-324, 1.7976931348623157e308, 1e22, 709.78, 710.0, -745.2,
    0.49999999999999994, 4503599627370496.5, 9007199254740993.0, 1e-9, 123456.789]
  for x in special {
    for y in special { show(x, y) }
  }
  // Numbers all over the place, from a small generator of our own.
  var seed = 12345
  for _ in 0..1500 {
    seed = (seed * 1103515245 + 12345) % 2147483648
    let a = seed.to_float() / 2147483648.0
    seed = (seed * 1103515245 + 12345) % 2147483648
    let b = seed.to_float() / 2147483648.0
    seed = (seed * 1103515245 + 12345) % 2147483648
    let size = 10.0.pow((seed % 41 - 20).to_float())
    show((a - 0.5) * size, (b - 0.5) * 20.0)
  }
}
";
    let found = output(source);
    assert_eq!(found.lines().count(), 3 * (26 * 26 + 1500));
}

#[test]
fn sorting() {
    let source = "
struct Card { rank: Int, suit: String }

fn main() {
  // The questions and their order are the same in both.
  for length in 0..12 {
    var xs: Array<Int> = []
    for i in 0..length { xs.push(i * 7 % 5) }
    var asked: Array<String> = []
    let sorted = xs.sorted_by(fn(a, b) {
      asked.push(\"{a}<{b}\")
      a < b
    })
    let questions = asked.join(\" \")
    print(\"{xs} {sorted} {questions}\")
  }
  // An answer that makes no sense still gives the same order.
  var turn = 0
  print([1, 2, 3, 4, 5, 6, 7, 8, 9].sorted_by(fn(a, b) {
    turn += 1
    turn % 3 == 0
  }))
  // Equal items stay in their order.
  var cards: Array<Card> = []
  var seed = 7
  for _ in 0..200 {
    seed = (seed * 1103515245 + 12345) % 2147483648
    cards.push(Card { rank: seed % 13, suit: [\"♠\", \"♥\", \"♦\", \"♣\"][seed / 13 % 4] })
  }
  let by_rank = cards.sorted_by(fn(a, b) { a.rank < b.rank })
  print(by_rank)
  print(by_rank.sorted_by(fn(a, b) { a.suit < b.suit }).map(fn(card) { card.rank }))
  print(cards.map(fn(card) { card.rank }).sorted())
  print(cards.map(fn(card) { card.suit }).sorted().join(\"\"))
  print(cards.map(fn(card) { card.rank.to_float() / 3.0 }).sorted().reversed())
  // A function that stops the program.
  print([3, 1, 2].sorted_by(fn(a, b) {
    if a == 2 { panic(\"no twos\") }
    a < b
  }))
}
";
    let seen = crate::engine::both(source);
    assert_eq!(seen.code, 101);
    assert!(seen.errors.contains("no twos"), "{}", seen.errors);
    assert_eq!(seen.output.lines().count(), 18);
}

/// A sorted or reversed array holds the same items as the old one. A change
/// of one of them must not show in the other.
#[test]
fn new_arrays_share_their_items() {
    let source = body!(
        "  let grid = [[3, 3], [1], [2, 2, 2]]
  var backwards = grid.reversed()
  var by_length = grid.sorted_by(fn(a, b) { a.length() < b.length() })
  backwards[0].push(9)
  backwards[2][0] = 9
  by_length[0].push(8)
  by_length[2][0] = 8
  print(grid)
  print(backwards)
  print(by_length)
  var words = [\"b\", \"a\"]
  var sorted = words.sorted()
  sorted.push(\"c\")
  words[0] = \"z\"
  print([words, sorted, sorted.reversed()])"
    );
    let wanted = "[[3, 3], [1], [2, 2, 2]]\n[[2, 2, 2, 9], [1], [9, 3]]\n\
                  [[1, 8], [3, 3], [8, 2, 2]]\n[[\"z\", \"a\"], [\"a\", \"b\", \"c\"], [\"c\", \"b\", \"a\"]]\n";
    assert_eq!(output(source), wanted);
}

/// `get`, `first` and `last` put an item into an `Option` while the array
/// still holds it. A later change through the array must not reach the
/// `Option`.
#[test]
fn an_item_in_an_option_and_in_its_array() {
    let source = r#"
fn rows() -> Array<Array<Int>> {
  var rows: Array<Array<Int>> = []
  rows.push([1])
  rows.push([2])
  rows
}

fn main() {
  var a = rows()
  let got = a.get(0)
  let first = a.first()
  let last = a.last()
  a[0].push(9)
  a[1][0] = 9
  print([got, first, last])
  print(a)
}
"#;
    let wanted = "[Some([1]), Some([1]), Some([2])]\n[[1, 9], [9]]\n";
    assert_eq!(output(source), wanted);
}

/// Texts that don't fit into the memory that is there from the start, so it
/// has to grow, and characters that get longer in upper case.
#[test]
fn long_texts() {
    let source = body!(
        "  let long = \"aß🐢 ŉ\".repeat(30000)
  let upper = long.to_upper()
  print(upper.length())
  print(upper.slice(0, 14))
  print(upper.to_lower().slice(0, 14))
  print(upper.to_lower().to_upper() == upper)
  print(\"  {long}\\n\".trim() == long)
  let parts = long.split(\"🐢\")
  print(parts.length())
  print(parts[29999])
  print(long.replace(\"ß\", \"\").length())
  print(long.replace(\" \", \"\\n\").lines().length())
  print(long.index_of(\"ŉa\"))
  print(1e300.to_fixed(100).length())
  print((-1.7976931348623157e308).to_fixed(100).slice(0, 12))"
    );
    let wanted = "210000\nASS🐢 ʼNASS🐢 ʼN\nass🐢 ʼnass🐢 ʼn\ntrue\ntrue\n30001\n ŉaß\n\
                  120000\n30001\nSome(4)\n402\n-17976931348\n";
    assert_eq!(output(source), wanted);
}

/// The methods that can stop a program do it with the same words.
#[test]
fn panics() {
    let programs = [
        "  let smallest = -9223372036854775807 - 1\n  print(smallest.abs())",
        "  let base = 10\n  print(base.pow(19))",
        "  let base = -10\n  print(base.pow(19))",
        "  let exponent = -2\n  print(2.pow(exponent))",
        "  let nothing = 0.0 / 0.0\n  print(nothing.to_int())",
        "  print(1e19.to_int())",
        "  print((-1e300).to_int())",
        "  print(9223372036854775808.0.to_int())",
        "  print((-9223372036854777856.0).to_int())",
        "  print((1.0 / 0.0).to_int())",
        "  let digits = 101\n  print(1.5.to_fixed(digits))",
        "  print(1.5.to_fixed(-1))",
        "  print(\"abc\".repeat(1000000000))",
        "  print(\"abc\".repeat(9223372036854775807))",
    ];
    for program in programs {
        let message = crate::engine::panic_message(body!(program));
        assert!(message.starts_with("panic: "), "{message}");
    }
}
