//! Messages about maps and their entries.

use crate::codes;

snapshots! {
    keys: [
        body!("  let points = [1.5: \"a\", 2.5: \"b\"]"),
        "struct P { x: Int }\nfn f(p: P) -> Map<P, Int> { [p: 1] }\n",
        body!("  let scores: Map<String, Int> = [1: 2]"),
        body!("  let mixed = [\"a\": 1, 2: 3]"),
    ];
    key_twice: [
        body!("  let ages = [\"Ada\": 36, \"Alan\": 41, \"Ada\": 37]"),
        body!("  let signs = [-1: \"minus\", 1: \"plus\", -1: \"minus again\"]"),
    ];
    walking_a_map: [
        body!("  let ages = [\"Ada\": 36]\n  for age in ages { print(age) }"),
        body!("  let ages = [\"Ada\": 36]\n  for (name, age) in ages { print(name) }"),
        body!("  for (a, b) in 0..10 { print(a) }"),
        body!("  for (a, b) in [\"x\", \"y\"] { print(a) }"),
        body!("  let ages = [\"Ada\": 36]\n  for (x, x) in ages.entries() { print(x) }"),
    ];
    entries: [
        body!("  let entry = MapEntry { key: \"Ada\", value: 36 }"),
        body!("  var entries = [\"Ada\": 36].entries()\n  entries[0].value = 37"),
        body!("  let entries = [\"Ada\": [36]].entries()\n  var first = entries[0]\n  first.value.push(1)"),
        body!("  let entries = [\"Ada\": 36].entries()\n  print(entries[0].name)"),
    ];
    wrong_parts: [
        body!("  let ages = [\"Ada\": 36]\n  print(ages[36])"),
        body!("  let ages = [\"Ada\": 36]\n  print(ages.get(36))"),
        body!("  var ages = [\"Ada\": 36]\n  ages[\"Alan\"] = \"41\""),
        body!("  let ages = [\"Ada\": 36]\n  ages.remove(\"Ada\")"),
        body!("  let nothing = [:]"),
    ];
}

/// Code with maps that has no mistakes.
#[test]
fn correct_maps() {
    let source = body!(
        "  var ages: Map<String, Int> = [:]
  ages[\"Ada\"] = 36
  ages[\"Ada\"] += 1
  let flags = [true: \"yes\", false: \"no\"]
  var grid: Map<Int, Array<Int>> = [0: []]
  grid[0].push(1)
  for (name, age) in ages.entries() { print(\"{name} {age}\") }
  for (_, age) in ages.entries() { print(age) }
  for (name, _) in ages.entries() { print(name) }
  for entry in ages.entries() { print(entry.key) }
  ages.each(fn(name, age) { print(\"{name}: {age}\") })
  print(flags.keys())\n  print(flags.values())
  print(ages == [\"Ada\": 37] && grid.contains_key(0))
  ages.remove(\"Ada\")
  ages.clear()"
    );
    assert_eq!(codes(source), [""; 0]);
}
