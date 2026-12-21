//! Random programs that pass arrays and structs around and change them. A
//! change must show up in the place that was changed, and nowhere else. The
//! interpreter says what is right.
//!
//! Closures take part too. They hold the variables that they use, so most
//! variables of `main` live in boxes, and a function that a method calls can
//! change the very array that the method walks over.
//!
//! The parts are boxed. Without that, their types nest so deeply that making
//! a program needs more stack than a test has.

use proptest::prelude::*;

use crate::engine::{TooBig, try_both};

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
  // These hold variables of `main`, and the last one changes them.
  let with_length = fn(items: Array<Int>) -> Array<Int> {
    var mine = items
    mine.push(xs.length() + q.n)
    mine
  }
  let put_away = fn(items: Array<Int>) -> Array<Int> {
    let before = ys
    ys = items
    grid.push(before)
    p.items.push(before.length())
    before
  }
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
        1 => items().prop_map(|a| format!("with_length({a})")),
        1 => items().prop_map(|a| format!("put_away({a})")),
        1 => (items(), number()).prop_map(|(a, n)| format!("{a}.map(fn(x) {{ x + {n} }})")),
        1 => (items(), number()).prop_map(|(a, n)| format!("{a}.filter(fn(x) {{ x != {n} }})")),
        // The function changes a place while `map` walks over another one,
        // or over the same one. The limit is there because an array that
        // doubles in a loop soon needs more memory than a test gets.
        1 => (items(), items()).prop_map(|(a, b)| {
            format!("{a}.map(fn(x) {{\nif {b}.length() < 30 {{ {b}.push(x) }}\nx * 2\n}})")
        }),
        1 => (items(), at()).prop_map(|(a, k)| format!("{a}.slice(0, min({a}.length(), {k}))")),
        1 => (items(), items(), at()).prop_map(|(a, b, k)| {
            format!("{a}.concat({b}.slice(0, min({b}.length(), {k})))")
        }),
    ]
    .boxed()
}

fn rows_value() -> BoxedStrategy<String> {
    prop_oneof![
        4 => rows(),
        1 => (items_value(), items_value()).prop_map(|(a, b)| format!("[{a}, {b}]")),
        1 => rows().prop_map(|a| format!("grown({a})")),
        1 => rows().prop_map(|a| format!("{a}.map(changed)")),
        1 => rows().prop_map(|a| format!("{a}.map(with_length)")),
        1 => (rows(), number()).prop_map(|(a, n)| {
            format!("{a}.map(fn(row) {{\nvar mine = row\nmine.push({n})\nmine\n}})")
        }),
        1 => (rows(), at()).prop_map(|(a, k)| format!("{a}.filter(fn(row) {{ row.length() > {k} }})")),
        1 => (rows(), items()).prop_map(|(a, b)| format!("{a}.filter(fn(row) {{ row != {b} }})")),
        1 => (rows(), at()).prop_map(|(a, k)| format!("{a}.slice(0, min({a}.length(), {k}))")),
        1 => (rows(), rows(), at()).prop_map(|(a, b, k)| {
            format!("{a}.concat({b}.slice(0, min({b}.length(), {k})))")
        }),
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
        1 => (at(), pair()).prop_map(|(k, a)| {
            format!("ps.map(swapped).filter(fn(one) {{ one != {a} }}).get({k}).unwrap_or({a})")
        }),
        1 => (number(), pair()).prop_map(|(n, a)| {
            format!("ps.find(fn(one) {{ one.n == {n} }}).unwrap_or({a})")
        }),
    ]
    .boxed()
}

/// A way to get the rows of `fresh`, or some of them, into a second array.
fn taken() -> BoxedStrategy<String> {
    prop_oneof![
        at().prop_map(|k| format!("fresh.slice(0, min(fresh.length(), {k}))")),
        at().prop_map(|k| format!("fresh.slice(min(fresh.length(), {k}), fresh.length())")),
        Just("fresh.concat(fresh)".to_string()),
        rows().prop_map(|a| format!("fresh.concat({a})")),
        rows().prop_map(|a| format!("{a}.slice(0, min({a}.length(), 1)).concat(fresh)")),
        at().prop_map(|k| format!("fresh.filter(fn(row) {{ row.length() != {k} }})")),
        Just("fresh.map(fn(row) { row })".to_string()),
        Just("fresh.fold(fresh.slice(0, 0), fn(all, row) { all.concat([row]) })".to_string()),
        Just("[fresh.first().unwrap_or([]), fresh.last().unwrap_or([])]".to_string()),
        at().prop_map(|k| format!("[fresh.get({k}).unwrap_or([]), fresh.get(0).unwrap_or([])]")),
        at().prop_map(|k| {
            format!("[fresh.find(fn(row) {{ row.length() > {k} }}).unwrap_or([]), fresh[0]]")
        }),
        // Through closures: one holds the variable, one holds the value.
        Just("{\nlet give = fn() { fresh }\ngive()\n}".to_string()),
        Just("{\nlet now = fresh\nlet give = fn() { now }\ngive()\n}".to_string()),
        Just(
            "{\nvar out = fresh.slice(0, 0)\nfresh.each(fn(row) { out.push(row) })\nout\n}"
                .to_string()
        ),
    ]
    .boxed()
}

/// A change of one of two arrays of rows that may hold the same rows.
fn change_of_rows() -> BoxedStrategy<String> {
    let name = || prop::sample::select(vec!["fresh", "taken"]);
    let at = || 0i64..3;
    prop_oneof![
        3 => (name(), at(), number()).prop_map(|(a, k, n)| {
            format!("if {a}.length() > {k} {{ {a}[{k}].push({n}) }}\n")
        }),
        3 => (name(), at(), number()).prop_map(|(a, k, n)| {
            format!("if {a}.length() > {k} && {a}[{k}].length() > 0 {{ {a}[{k}][0] += {n} }}\n")
        }),
        1 => (name(), at()).prop_map(|(a, k)| {
            format!("if {a}.length() > {k} {{ print({a}[{k}].pop()) }}\n")
        }),
        1 => (name(), at()).prop_map(|(a, k)| format!("if {a}.length() > {k} {{ {a}[{k}].clear() }}\n")),
        1 => (name(), items_value()).prop_map(|(a, b)| format!("{a}.push({b})\n")),
        1 => name().prop_map(|a| format!("print({a}.pop())\n")),
        1 => (name(), name()).prop_map(|(a, b)| format!("print({a} == {b})\n")),
    ]
    .boxed()
}

/// Rows that nobody else holds yet get into a second array, and then both
/// sides change. Elsewhere in these programs nearly every row is held by
/// somebody already, which hides a method that forgets to say so.
fn fresh_rows() -> BoxedStrategy<String> {
    let changes = prop::collection::vec(change_of_rows(), 1..5).prop_map(|all| all.concat());
    // How the two arrays come to be, and what is printed at the end.
    let start = prop_oneof![
        3 => taken().prop_map(|taken| (format!("var taken = {taken}\n"), "")),
        // A closure gives out the value that it holds, more than once.
        1 => Just((
            "let held = fresh\nlet give = fn() { held }\nvar taken = give()\nfresh = give()\n"
                .to_string(),
            "print(give())\n",
        )),
    ];
    (number(), items_value(), start, changes, rows())
        .prop_map(|(n, items, (start, end), changes, rows)| {
            format!(
                "if true {{\nvar fresh = [[{n}, 2], {items}, [3], [4, 5, 6]]\n\
                 {start}{changes}print(fresh)\nprint(taken)\n{end}{rows} = taken\n}}\n"
            )
        })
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
        4 => fresh_rows(),
        2 => (items_value(), items_value()).prop_map(|(a, b)| format!("print({a} == {b})\n")),
        2 => (rows_value(), rows_value()).prop_map(|(a, b)| format!("print({a} != {b})\n")),
        2 => (pair_value(), pair_value()).prop_map(|(a, b)| format!("print({a} == {b})\n")),
        1 => (rows(), items_value()).prop_map(|(a, b)| format!("print({a}.contains({b}))\n")),
        1 => (items(), items()).prop_map(|(a, b)| {
            format!("{a}.each(fn(x) {{\nif {b}.length() < 30 {{ {b}.push(x) }}\n}})\n")
        }),
        1 => (rows(), rows(), at()).prop_map(|(a, b, k)| {
            format!("{a}.each(fn(row) {{\nif {b}.length() > {k} {{ {b}[{k}] = row }}\n}})\n")
        }),
        1 => (rows(), items()).prop_map(|(a, b)| {
            format!("{b} = {a}.fold({b}, fn(all, row) {{ all.concat(row.slice(0, min(row.length(), 1))) }})\n")
        }),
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
    #![proptest_config(crate::engine::random_programs(150))]

    #[test]
    fn changes_stay_where_they_are_made(code in statements()) {
        // Some programs double their arrays in loops and need more memory
        // than the test engine has. Such a case is skipped, and proptest
        // counts it as a rejected case: too many of them fail the test.
        let ran = try_both(&format!("{START}{code}{END}"));
        if ran.is_err() {
            eprintln!("skipped: {}", TooBig.message());
        }
        prop_assume!(ran.is_ok(), "{}", TooBig.message());
    }
}
