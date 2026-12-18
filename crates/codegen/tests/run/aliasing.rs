//! Random programs that pass arrays and structs around and change them. A
//! change must show up in the place that was changed, and nowhere else. The
//! interpreter says what is right.
//!
//! The parts are boxed. Without that, their types nest so deeply that making
//! a program needs more stack than a test has.

use proptest::prelude::*;

use crate::engine::both;

const START: &str = "
struct Pair { items: Array<Int>, rows: Array<Array<Int>>, n: Int }

fn changed(items: Array<Int>) -> Array<Int> {
  var mine = items
  mine.push(mine.length())
  if mine.length() > 1 { mine[0] -= 1 }
  mine
}

fn grown(rows: Array<Array<Int>>) -> Array<Array<Int>> {
  var mine = rows
  if mine.length() > 0 { mine[0].push(7) }
  mine.push([8])
  mine
}

fn swapped(pair: Pair) -> Pair {
  var mine = pair
  mine.rows.push(mine.items)
  mine.items.push(mine.n)
  mine.n += 1
  mine
}

fn main() {
  var xs = [1, 2, 3]
  var ys = [4, 5, 6]
  var grid = [[10, 11, 12], [20, 21, 22], [30, 31, 32]]
  var other = [xs, ys, xs]
  var p = Pair { items: xs, rows: grid, n: 0 }
  var q = Pair { items: [7, 8, 9], rows: other, n: 100 }
  var ps = [p, q, p]
";

const END: &str = "
  print(xs)
  print(ys)
  print(grid)
  print(other)
  print(p)
  print(q)
  print(ps)
}
";

fn at() -> BoxedStrategy<String> {
    prop_oneof![
        6 => (0i64..3).prop_map(|n| n.to_string()),
        1 => (-1i64..6).prop_map(|n| n.to_string()),
        1 => Just("xs.length() - 1".to_string()),
        1 => Just("p.n".to_string()),
    ]
    .boxed()
}

fn number() -> BoxedStrategy<String> {
    prop_oneof![
        3 => (-50i64..50).prop_map(|n| n.to_string()),
        1 => Just("p.n".to_string()),
        1 => Just("q.n + 1".to_string()),
        1 => Just("ys.length()".to_string()),
    ]
    .boxed()
}

/// A place that holds a struct.
fn pair() -> BoxedStrategy<String> {
    prop_oneof![
        Just("p".to_string()),
        Just("q".to_string()),
        at().prop_map(|k| format!("ps[{k}]")),
    ]
    .boxed()
}

/// A place that holds an array of arrays.
fn rows() -> BoxedStrategy<String> {
    prop_oneof![
        Just("grid".to_string()),
        Just("other".to_string()),
        pair().prop_map(|p| format!("{p}.rows")),
    ]
    .boxed()
}

/// A place that holds an array of numbers.
fn items() -> BoxedStrategy<String> {
    prop_oneof![
        Just("xs".to_string()),
        Just("ys".to_string()),
        pair().prop_map(|p| format!("{p}.items")),
        (rows(), at()).prop_map(|(rows, k)| format!("{rows}[{k}]")),
    ]
    .boxed()
}

fn items_value() -> BoxedStrategy<String> {
    prop_oneof![
        4 => items(),
        1 => (number(), number()).prop_map(|(a, b)| format!("[{a}, {b}]")),
        1 => items().prop_map(|a| format!("changed({a})")),
        1 => (items(), at(), number())
            .prop_map(|(a, k, n)| format!("{{ {a}[{k}] = {n}\n {a} }}")),
    ]
    .boxed()
}

fn rows_value() -> BoxedStrategy<String> {
    prop_oneof![
        4 => rows(),
        1 => (items_value(), items_value()).prop_map(|(a, b)| format!("[{a}, {b}]")),
        1 => rows().prop_map(|a| format!("grown({a})")),
    ]
    .boxed()
}

fn pair_value() -> BoxedStrategy<String> {
    prop_oneof![
        4 => pair(),
        1 => (items_value(), rows_value(), number())
            .prop_map(|(a, b, n)| format!("Pair {{ items: {a}, rows: {b}, n: {n} }}")),
        1 => (rows_value(), items_value())
            .prop_map(|(b, a)| format!("Pair {{ rows: {b}, n: 5, items: {a} }}")),
        1 => pair().prop_map(|a| format!("swapped({a})")),
    ]
    .boxed()
}

fn statements() -> impl Strategy<Value = String> {
    let sign = || prop::sample::select(vec!["=", "+=", "-=", "*="]);
    let simple = prop_oneof![
        3 => (items(), items_value()).prop_map(|(a, b)| format!("{a} = {b}\n")),
        3 => (rows(), rows_value()).prop_map(|(a, b)| format!("{a} = {b}\n")),
        3 => (pair(), pair_value()).prop_map(|(a, b)| format!("{a} = {b}\n")),
        1 => pair_value().prop_map(|a| format!("ps.push({a})\n")),
        1 => (at(), pair_value()).prop_map(|(k, a)| format!("ps.insert({k}, {a})\n")),
        4 => (items(), number()).prop_map(|(a, n)| format!("{a}.push({n})\n")),
        3 => (rows(), items_value()).prop_map(|(a, b)| format!("{a}.push({b})\n")),
        5 => (items(), at(), sign(), number())
            .prop_map(|(a, k, op, n)| format!("{a}[{k}] {op} {n}\n")),
        2 => (rows(), at(), items_value()).prop_map(|(a, k, b)| format!("{a}[{k}] = {b}\n")),
        2 => (pair(), sign(), number()).prop_map(|(a, op, n)| format!("{a}.n {op} {n}\n")),
        1 => items().prop_map(|a| format!("print({a}.pop())\n")),
        1 => rows().prop_map(|a| format!("print({a}.pop())\n")),
        1 => (items(), at(), number()).prop_map(|(a, k, n)| format!("{a}.insert({k}, {n})\n")),
        1 => (rows(), at(), items_value())
            .prop_map(|(a, k, b)| format!("{a}.insert({k}, {b})\n")),
        1 => (rows(), at()).prop_map(|(a, k)| format!("{a}.remove({k})\n")),
        1 => items().prop_map(|a| format!("{a}.clear()\n")),
        1 => items_value().prop_map(|a| format!("print({a})\n")),
        1 => pair_value().prop_map(|a| format!("print({a})\n")),
    ];
    simple.prop_recursive(3, 24, 5, |inner| {
        let many = prop::collection::vec(inner, 1..5).prop_map(|all| all.concat());
        prop_oneof![
            3 => many.clone(),
            // A loop walks its array as it was, whatever the body changes.
            1 => (items_value(), items(), many.clone())
                .prop_map(|(a, b, code)| format!("for x in {a} {{\n{b}.push(x)\n{code}}}\n")),
            1 => (rows_value(), items(), many.clone())
                .prop_map(|(a, b, code)| format!("for row in {a} {{\n{code}{b} = row\n}}\n")),
            1 => (pair(), many.clone()).prop_map(|(a, code)| {
                format!("for one in ps {{\n{code}{a} = one\n}}\n")
            }),
            // A name for a value, which later changes can't reach.
            1 => (items_value(), many.clone())
                .prop_map(|(a, code)| format!("if true {{\nlet kept = {a}\n{code}print(kept)\n}}\n")),
            1 => (pair_value(), rows(), many).prop_map(|(a, b, code)| {
                format!(
                    "if true {{\nvar kept = {a}\n{code}kept.items.push(1)\n\
                     {b} = kept.rows\nprint(kept)\n}}\n"
                )
            }),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(std::env::var("PROPTEST_CASES").ok().and_then(|n| n.parse().ok()).unwrap_or(150)) })]

    #[test]
    fn changes_stay_where_they_are_made(code in statements()) {
        both(&format!("{START}{code}{END}"));
    }
}
