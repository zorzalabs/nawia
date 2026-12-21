//! Maps and their entries, in both ways.

use proptest::prelude::*;

use crate::engine::{map_room, output, panic_message};

#[test]
fn keys_stay_in_the_order_in_which_they_came() {
    let source = body!(
        r#"  var ages = ["Ada": 36, "Alan": 41, "Grace": 85]
  ages["Alan"] = 42
  ages["Edsger"] = 72
  print(ages)
  ages.remove("Ada")
  ages.remove("nobody")
  ages["Ada"] = 37
  print(ages)
  ages["Grace"] += 1
  print("{ages.keys()} {ages.values()} {ages.length()} {ages.is_empty()}")
  print([ages.get("Ada"), ages.get("Linus")])
  print([ages.contains_key("Alan"), ages.contains_key("alan")])
  ages.clear()
  print("{ages} {ages.length()} {ages.is_empty()}")
  ages["new"] = 1
  print(ages)"#
    );
    let wanted = r#"["Ada": 36, "Alan": 42, "Grace": 85, "Edsger": 72]
["Alan": 42, "Grace": 85, "Edsger": 72, "Ada": 37]
["Alan", "Grace", "Edsger", "Ada"] [42, 86, 72, 37] 4 false
[Some(37), None]
[true, false]
[:] 0 true
["new": 1]
"#;
    assert_eq!(output(source), wanted);
}

#[test]
fn keys_of_every_kind() {
    let source = body!(
        r#"  var flags = [true: "yes"]
  flags[false] = "no"
  print(flags)
  var numbers = [-1: "minus", 0: "zero", 9223372036854775807: "big"]
  numbers[-9223372036854775807 - 1] = "small"
  print(numbers)
  print(numbers[-1] + numbers[9223372036854775807])
  let odd = ["": 0, "a\"b": 1, "line\nbreak": 2, "żółw": 3, "🐢": 4]
  print(odd)
  print(odd["żółw"] + odd["🐢"] + odd[""])
  let units: Map<String, Unit> = ["a": (), "b": ()]
  print(units)
  print(units.values())
  // Two keys that turn out the same: the later value wins.
  let two = 2
  print([1 + 1: "first", two: "second"])"#
    );
    let wanted = r#"[true: "yes", false: "no"]
[-1: "minus", 0: "zero", 9223372036854775807: "big", -9223372036854775808: "small"]
minusbig
["": 0, "a\"b": 1, "line\nbreak": 2, "żółw": 3, "🐢": 4]
7
["a": (), "b": ()]
[(), ()]
[2: "second"]
"#;
    assert_eq!(output(source), wanted);
}

#[test]
fn maps_inside_of_other_values() {
    let source = r#"
struct Team { name: String, scores: Map<String, Array<Int>> }

fn to_string(team: Team) -> String { "{team.name}: {team.scores.length()} players" }

fn main() {
  var team = Team { name: "red", scores: ["Ada": [1]] }
  team.scores["Ada"].push(2)
  team.scores["Alan"] = [3]
  team.scores["Alan"][0] += 10
  print(team)
  print(team.scores)
  var grid: Map<Int, Map<Int, String>> = [:]
  grid[0] = [:]
  grid[0][1] = "a"
  grid[0][2] = "b"
  grid[1] = grid[0]
  grid[1][1] = "c"
  print(grid)
  let maybe: Option<Map<String, Int>> = Some(["a": 1])
  print(maybe)
  print("{["x": [1.5, 2.0]]}")
  print(["x": [1.5, 2.0]].to_string().length())
}
"#;
    let wanted = r#"red: 2 players
["Ada": [1, 2], "Alan": [13]]
[0: [1: "a", 2: "b"], 1: [1: "c", 2: "b"]]
Some(["a": 1])
["x": [1.5, 2.0]]
17
"#;
    assert_eq!(output(source), wanted);
}

/// `get` puts a value into an `Option` while the map still holds it.
#[test]
fn a_value_in_an_option_and_in_its_map() {
    let source = body!(
        r#"  var m: Map<Int, Array<Int>> = [:]
  m[0] = [1]
  let got = m.get(0)
  m[0].push(2)
  print([got, m.get(0)])"#
    );
    assert_eq!(output(source), "[Some([1]), Some([1, 2])]\n");
}

#[test]
fn equal_maps_have_the_same_keys_and_values_in_any_order() {
    let source = body!(
        r#"  let a = ["x": [1], "y": [2]]
  var b: Map<String, Array<Int>> = [:]
  b["y"] = [2]
  b["x"] = [1]
  print([a == b, a != b])
  b["x"].push(3)
  print([a == b, a != b])
  print(["x": 1] == ["x": 1, "y": 2])
  print(["x": 1, "y": 2] == ["x": 1, "z": 2])
  let empty: Map<Int, Int> = [:]
  print([empty == [:], [1: 1] == [1: 1]])
  print(["n": 0.0 / 0.0] == ["n": 0.0 / 0.0])"#
    );
    let wanted = "[true, false]\n[false, true]\nfalse\nfalse\n[true, true]\nfalse\n";
    assert_eq!(output(source), wanted);
}

#[test]
fn each_and_its_function() {
    let source = body!(
        r#"  var total = 0
  let prices = ["tea": 3, "cake": 5]
  prices.each(fn(name, price) {
    total += price
    print("{name} costs {price}")
  })
  print(total)
  // The function changes the map. The walk sees the map as it was.
  var counts = ["a": 1, "b": 2]
  counts.each(fn(key, count) {
    counts[key] = count * 10
    counts["{key}{key}"] = 0
  })
  print(counts)
  let empty: Map<String, Int> = [:]
  empty.each(fn(key, count) { print("never") })"#
    );
    let wanted = "tea costs 3\ncake costs 5\n8\n[\"a\": 10, \"b\": 20, \"aa\": 0, \"bb\": 0]\n";
    assert_eq!(output(source), wanted);
}

#[test]
fn entries_in_order() {
    let source = body!(
        r#"  var ages = ["Ada": 36, "Alan": 41]
  for (name, age) in ages.entries() {
    print("{name} is {age}")
  }
  for (name, _) in ages.entries() { print(name) }
  for (_, age) in ages.entries() { print(age) }
  for (_, _) in ages.entries() { print("one") }
  let entries = ages.entries()
  print(entries)
  print(entries[1].key)
  print(entries[0] == ages.entries()[0])
  print(entries[0] == entries[1])
  print("{entries[0]}")
  let empty: Map<Bool, Int> = [:]
  print(empty.entries())
  for (key, value) in empty.entries() { print("never") }
  // Changing the map in the loop changes nothing that the loop sees.
  for (name, age) in ages.entries() {
    ages[name] = age + 1
    ages["{name}!"] = 0
  }
  print(ages)
  print(entries)
  var lists = ["a": [1]]
  for (key, list) in lists.entries() {
    lists[key].push(2)
    print(list)
  }
  print(lists)"#
    );
    let wanted = r#"Ada is 36
Alan is 41
Ada
Alan
36
41
one
one
[MapEntry { key: "Ada", value: 36 }, MapEntry { key: "Alan", value: 41 }]
Alan
true
false
MapEntry { key: "Ada", value: 36 }
[]
["Ada": 37, "Alan": 42, "Ada!": 0, "Alan!": 0]
[MapEntry { key: "Ada", value: 36 }, MapEntry { key: "Alan", value: 41 }]
[1]
["a": [1, 2]]
"#;
    assert_eq!(output(source), wanted);
}

#[test]
fn closures_and_maps() {
    let source = body!(
        r#"  var seen: Map<String, Int> = [:]
  let count = fn(word: String) { seen[word] = seen.get(word).unwrap_or(0) + 1 }
  for word in "a b a c a b".split(" ") { count(word) }
  print(seen)
  let kept = seen
  let more = fn() { seen.remove("a") }
  more()
  print([kept, seen])
  let names = seen.keys().map(fn(key) { key.to_upper() })
  print(names)"#
    );
    let wanted = r#"["a": 3, "b": 2, "c": 1]
[["a": 3, "b": 2, "c": 1], ["b": 2, "c": 1]]
["B", "C"]
"#;
    assert_eq!(output(source), wanted);
}

/// Enough keys for the table of slots to grow many times, with keys that
/// have the same hash modulo small numbers.
#[test]
fn many_keys() {
    let source = body!(
        r#"  var squares: Map<Int, Int> = [:]
  for i in 0..20000 { squares[i * 1024] = i * i }
  var words: Map<String, Int> = [:]
  for i in 0..5000 { words["word{i}"] = i }
  var sum = 0
  for i in 0..20000 { sum += squares[i * 1024] }
  for i in 0..5000 { sum += words["word{i}"] }
  for i in 0..10000 { squares.remove(i * 2048) }
  for i in 0..2500 { words.remove("word{i * 2}") }
  print([sum, squares.length(), words.length()])
  print([squares.get(1024), squares.get(2048), words.get("word1"), words.get("word2")])
  print(squares.keys().slice(0, 3))
  squares[0] = -1
  print(squares.keys().slice(9999, 10001))"#
    );
    let wanted = "[2666479167500, 10000, 2500]\n[Some(1), None, Some(1), None]\n\
                  [1024, 3072, 5120]\n[20478976, 0]\n";
    assert_eq!(output(source), wanted);
}

/// Keys that come and go all the time. The holes that `remove` leaves are
/// cleaned up, so the rows of the map never get much room. The interpreter
/// has a test of its own for the same (`map.rs`).
#[test]
fn keys_that_come_and_go_all_the_time() {
    let source = body!(
        r#"  var recent: Map<Int, Int> = [:]
  var sum = 0
  for i in 0..100000 {
    recent[i] = i
    if i >= 3 { recent.remove(i - 3) }
    sum += recent.length()
  }
  print([sum, recent.length()])
  print(recent)
  var names: Map<String, Int> = [:]
  for i in 0..20000 {
    names["name {i}"] = i
    names.remove("name {i - 1}")
  }
  print(names)"#
    );
    assert!(map_room(source) <= 64, "{}", map_room(source));
    let wanted = "[299997, 3]\n[99997: 99997, 99998: 99998, 99999: 99999]\n\
                  [\"name 19999\": 19999]\n";
    assert_eq!(output(source), wanted);
}

/// Room grows with the keys that are there, not with all that ever were.
#[test]
fn room_for_the_keys_that_are_there() {
    let source = body!(
        r#"  var m: Map<Int, Int> = [:]
  for round in 0..100 {
    for i in 0..1000 { m[round * 1000 + i] = i }
    for i in 0..1000 { m.remove(round * 1000 + i) }
  }
  print(m)"#
    );
    let room = map_room(source);
    assert!((1000..=4000).contains(&room), "{room}");
}

/// A map that shrinks a lot is made again while keys are taken out. Its
/// order, its lookups and new keys must not notice.
#[test]
fn a_map_that_shrinks() {
    let source = body!(
        r#"  var m: Map<Int, String> = [:]
  for i in 0..1000 { m[i] = "{i}" }
  for i in 0..1000 {
    if i % 100 != 7 { m.remove(i) }
  }
  print(m)
  print("{m.get(507)} {m.get(500)} {m.contains_key(7)} {m.length()}")
  m[3] = "back"
  m[107] = "new"
  print(m.keys())
  print(m[107])
  for i in 0..1000 { m.remove(1000 - i) }
  print("{m} {m.length()} {m.is_empty()}")
  m[1] = "one"
  print(m)
  var other: Map<Int, String> = [:]
  for i in 0..40 { other[i] = "{i}" }
  let kept = other
  for i in 0..39 { other.remove(i) }
  print("{other.length()} {kept.length()} {other == [39: "39"]}")"#
    );
    let wanted = r#"[7: "7", 107: "107", 207: "207", 307: "307", 407: "407", 507: "507", 607: "607", 707: "707", 807: "807", 907: "907"]
Some("507") None true 10
[7, 107, 207, 307, 407, 507, 607, 707, 807, 907, 3]
new
[:] 0 true
[1: "one"]
1 40 true
"#;
    assert_eq!(output(source), wanted);
}

/// The interpreter's tests show these messages in full.
#[test]
fn a_missing_key() {
    let cases = [
        (
            "  let ages = [\"Ada\": 36]\n  print(ages[\"Alan\"])",
            "\"Alan\"",
        ),
        (
            "  var ages = [\"Ada\": 36]\n  ages[\"Alan\"] += 1",
            "\"Alan\"",
        ),
        ("  var lists = [1: [1]]\n  lists[2].push(3)", "is 2"),
        (
            "  var grid = [true: [1: \"a\"]]\n  grid[false][1] = \"b\"",
            "is false",
        ),
        (
            "  let long = \"{\"x\".repeat(100)}\"\n  print([\"a\": 1][long])",
            "xxx...",
        ),
        (
            "  let tabs = [\"a\\tb\": 1]\n  print(tabs[\"a\\nb\"])",
            "\"a\\nb\"",
        ),
    ];
    for (code, key) in cases {
        let message = panic_message(body!(code));
        assert!(
            message.contains("doesn't have this key") && message.contains(key),
            "{message}"
        );
    }
}

// Random changes, checked against a simple model: a list of keys and
// values in order.

#[derive(Debug, Clone)]
enum Change {
    Set(u8, i8),
    Add(u8, i8),
    Remove(u8),
    Get(u8),
    Keep,
    Show,
}

fn change() -> impl Strategy<Value = Change> {
    let key = 0u8..8;
    prop_oneof![
        4 => (key.clone(), any::<i8>()).prop_map(|(k, v)| Change::Set(k, v)),
        1 => (key.clone(), any::<i8>()).prop_map(|(k, v)| Change::Add(k, v)),
        2 => key.clone().prop_map(Change::Remove),
        1 => key.prop_map(Change::Get),
        1 => Just(Change::Keep),
        1 => Just(Change::Show),
    ]
}

/// The program, and what it has to print.
fn program(changes: &[Change]) -> (String, String) {
    let mut code = String::from("  var m: Map<String, Int> = [:]\n  var kept = m\n");
    let mut model: Vec<(String, i64)> = Vec::new();
    let mut kept: Vec<(String, i64)> = Vec::new();
    let mut wanted = String::new();
    let show = |map: &[(String, i64)]| match map.is_empty() {
        true => "[:]".to_string(),
        false => {
            let entries: Vec<String> = map.iter().map(|(k, v)| format!("\"{k}\": {v}")).collect();
            format!("[{}]", entries.join(", "))
        }
    };
    for change in changes {
        match change {
            Change::Set(k, v) => {
                code += &format!("  m[\"k{k}\"] = {v}\n");
                let key = format!("k{k}");
                match model.iter_mut().find(|(known, _)| *known == key) {
                    Some(entry) => entry.1 = i64::from(*v),
                    None => model.push((key, i64::from(*v))),
                }
            }
            Change::Add(k, v) => {
                let key = format!("k{k}");
                code += &format!("  if m.contains_key(\"{key}\") {{ m[\"{key}\"] += {v} }}\n");
                if let Some(entry) = model.iter_mut().find(|(known, _)| *known == key) {
                    entry.1 += i64::from(*v);
                }
            }
            Change::Remove(k) => {
                code += &format!("  m.remove(\"k{k}\")\n");
                model.retain(|(known, _)| *known != format!("k{k}"));
            }
            Change::Get(k) => {
                code += &format!("  print(m.get(\"k{k}\"))\n");
                let found = model.iter().find(|(known, _)| *known == format!("k{k}"));
                wanted += &match found {
                    Some((_, v)) => format!("Some({v})\n"),
                    None => "None\n".to_string(),
                };
            }
            Change::Keep => {
                code += "  kept = m\n";
                kept = model.clone();
            }
            Change::Show => {
                code += "  print(m)\n  print(kept)\n";
                wanted += &format!("{}\n{}\n", show(&model), show(&kept));
            }
        }
    }
    code += "  print(m)\n  print(kept)\n  print(m.length())\n";
    wanted += &format!("{}\n{}\n{}\n", show(&model), show(&kept), model.len());
    (format!("fn main() {{\n{code}}}\n"), wanted)
}

proptest! {
    #![proptest_config(crate::engine::random_programs(64))]

    #[test]
    fn random_changes(changes in prop::collection::vec(change(), 0..150)) {
        let (source, wanted) = program(&changes);
        prop_assert_eq!(output(&source), wanted, "{}", source);
    }
}
