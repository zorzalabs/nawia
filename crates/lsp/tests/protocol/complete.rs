//! Completions.

use serde_json::{Value, json};

use crate::editor::{Editor, cursor, text_at};

const DECLARATIONS: &str = r#"struct Plot { area: Float, name: String }
enum Shape { Circle(Float), Square(Float), Empty }
let limit = 100

/// The size of a shape.
fn area(shape: Shape) -> Float { 0.0 }
fn name(plot: Plot, short: Bool) -> String { plot.name }
fn scaled(plot: Plot, by: Float) -> Plot { plot }
fn describe(plot: Plot) -> String { plot.name }
fn double(n: Int) -> Int { n * 2 }
fn total(numbers: Array<Int>) -> Int { numbers.fold(0, fn(a, b) { a + b }) }
fn count(words: Map<String, Int>) -> Int { words.length() }
fn shout(text: String) -> String { text.to_upper() }
"#;

/// The completions at the `|` of some statements in `main`.
fn complete(code: &str) -> (String, Vec<Value>) {
    complete_in(&format!("{DECLARATIONS}fn main() {{\n{code}\n}}\n"))
}

fn complete_in(marked: &str) -> (String, Vec<Value>) {
    let mut editor = Editor::new();
    let (text, answer) = editor.open_at("completion", marked);
    assert_eq!(answer["isIncomplete"], false);
    let mut items = match answer["items"].clone() {
        Value::Array(items) => items,
        other => panic!("{other}"),
    };
    // The order in which the editor shows them.
    let key = |item: &Value| {
        let sort = item["sortText"].as_str().or(item["label"].as_str());
        sort.unwrap_or_default().to_string()
    };
    items.sort_by_key(key);
    (text, items)
}

fn labels(items: &[Value]) -> Vec<&str> {
    items
        .iter()
        .map(|item| item["label"].as_str().expect("a label"))
        .collect()
}

/// The text after an item is chosen, with a `|` where the cursor ends up.
fn chosen(text: &str, items: &[Value], label: &str) -> String {
    let item = (items.iter().find(|item| item["label"] == label))
        .unwrap_or_else(|| panic!("no `{label}` in {:?}", labels(items)));
    // The cursor ends up where the snippet says, or behind the new text.
    let mut main = item["textEdit"].clone();
    let new = main["newText"].as_str().expect("new text");
    main["newText"] = json!(match item["insertTextFormat"] == 2 {
        true => new.replace("$0", "|"),
        false => format!("{new}|"),
    });
    let mut edits = vec![main];
    edits.extend(
        item["additionalTextEdits"]
            .as_array()
            .into_iter()
            .flatten()
            .cloned(),
    );
    let offset = |position: &Value| {
        let range = json!({ "start": { "line": 0, "character": 0 }, "end": position });
        text_at(text, &range).len()
    };
    // From the back, so that the places of the others stay right.
    edits.sort_by_key(|edit| std::cmp::Reverse(offset(&edit["range"]["start"])));
    let mut text = text.to_string();
    for edit in &edits {
        let (start, end) = (
            offset(&edit["range"]["start"]),
            offset(&edit["range"]["end"]),
        );
        text.replace_range(start..end, edit["newText"].as_str().expect("new text"));
    }
    let line = text
        .lines()
        .find(|line| line.contains('|'))
        .unwrap_or_default();
    line.trim().to_string()
}

/// One line for each item: what the editor shows.
fn show(items: &[Value]) -> String {
    let mut out = String::new();
    for item in items {
        let detail = item["detail"].as_str().unwrap_or_default();
        let words = item["documentation"]["value"].as_str().unwrap_or_default();
        let words = words.lines().next().unwrap_or_default();
        let line = format!(
            "{:<12} kind {:<2} {detail:<44} {words}",
            item["label"].as_str().expect("a label"),
            item["kind"]
        );
        out += line.trim_end();
        out += "\n";
    }
    out
}

#[test]
fn after_a_dot_on_a_struct() {
    let (text, items) = complete("  let plot = Plot { area: 1.0, name: \"a\" }\n  plot.|");
    // Fields first, then methods, then the functions that take a `Plot`.
    insta::assert_snapshot!(show(&items));
    assert_eq!(chosen(&text, &items, "area"), "plot.area|");
    assert_eq!(chosen(&text, &items, "to_string"), "plot.to_string()|");
    // A function goes in as a dot call, without its first parameter.
    assert_eq!(chosen(&text, &items, "describe"), "plot.describe()|");
    assert_eq!(chosen(&text, &items, "scaled"), "plot.scaled(|)");
}

/// `plot.name` is the field. So the function `name` is offered the other
/// way around, and choosing it rewrites the value and the dot.
#[test]
fn a_field_and_a_function_with_the_same_name() {
    let (text, items) = complete("  let plot = Plot { area: 1.0, name: \"a\" }\n  print(plot.na|)");
    let names = labels(&items);
    assert!(names.contains(&"name"), "the field: {names:?}");
    assert!(
        names.contains(&"name(plot, ...)"),
        "the function: {names:?}"
    );
    assert!(
        !names.contains(&"area(plot)"),
        "`area` takes a Shape: {names:?}"
    );
    assert_eq!(chosen(&text, &items, "name"), "print(plot.name|)");
    assert_eq!(
        chosen(&text, &items, "name(plot, ...)"),
        "print(name(plot, |))"
    );
    let function = items
        .iter()
        .find(|item| item["label"] == "name(plot, ...)")
        .unwrap();
    assert_eq!(function["filterText"], "name", "typing `na` still finds it");
    assert_eq!(function["kind"], 3);

    // The value before the dot can be more than a name.
    let (text, items) = complete(
        "  let plots = [Plot { area: 1.0, name: \"a\" }]\n  let n = plots[0].scaled(2.0).|",
    );
    assert_eq!(
        chosen(&text, &items, "name(plots[0].scaled(2.0), ...)"),
        "let n = name(plots[0].scaled(2.0), |)"
    );
}

#[test]
fn after_a_dot_on_an_array() {
    let (text, items) = complete("  var numbers = [1, 2]\n  numbers.|");
    insta::assert_snapshot!(show(&items));
    let names = labels(&items);
    assert_eq!(
        names.last(),
        Some(&"total"),
        "the function that fits comes last"
    );
    for other in ["double", "count", "shout", "area", "describe", "main"] {
        assert!(
            !names.contains(&other),
            "`{other}` doesn't take an Array<Int>"
        );
    }
    assert_eq!(chosen(&text, &items, "push"), "numbers.push(|)");
    assert_eq!(chosen(&text, &items, "length"), "numbers.length()|");
    assert_eq!(chosen(&text, &items, "total"), "numbers.total()|");
    // An array of something else doesn't get `total`.
    let (_, items) = complete("  let words = [\"a\"]\n  words.|");
    assert!(!labels(&items).contains(&"total"));
}

#[test]
fn after_a_dot_on_a_map() {
    let (text, items) = complete("  var words = [\"a\": 1]\n  words.|");
    insta::assert_snapshot!(show(&items));
    assert_eq!(chosen(&text, &items, "count"), "words.count()|");
    assert_eq!(chosen(&text, &items, "get"), "words.get(|)");
    // Another kind of map doesn't fit the function.
    let (_, items) = complete("  var words = [1: 1]\n  words.|");
    let names = labels(&items);
    assert!(
        names.contains(&"contains_key") && !names.contains(&"count"),
        "{names:?}"
    );
    // An entry has its two parts.
    let (_, items) = complete("  for entry in [1: \"a\"].entries() {\n    entry.|\n  }");
    assert_eq!(&labels(&items)[..2], ["key", "value"]);
    assert_eq!(items[1]["detail"], "MapEntry<Int, String>.value: String");
}

#[test]
fn after_a_dot_on_other_values() {
    let names = |code: &str| -> Vec<String> {
        let (_, items) = complete(code);
        labels(&items)
            .iter()
            .map(|label| label.to_string())
            .collect()
    };
    let has = |code: &str, wanted: &[&str], unwanted: &[&str]| {
        let names = names(code);
        for name in wanted {
            assert!(
                names.iter().any(|known| known == name),
                "{code}: no `{name}` in {names:?}"
            );
        }
        for name in unwanted {
            assert!(
                names.iter().all(|known| known != name),
                "{code}: `{name}` in {names:?}"
            );
        }
    };
    has(
        "  let n = 1\n  n.|",
        &["abs", "pow", "to_float", "to_string", "double"],
        &["shout", "sqrt"],
    );
    has("  2.5.|", &["sqrt", "round", "to_int"], &["double"]);
    has(
        "  \"a\".|",
        &["length", "split", "parse_int", "shout"],
        &["double", "push"],
    );
    has(
        "  let s = Circle(1.0)\n  s.|",
        &["area", "to_string"],
        &["describe"],
    );
    has(
        "  let maybe = [1].first()\n  maybe.|",
        &["unwrap_or", "is_some", "map"],
        &["double"],
    );
    has(
        "  \"a\".parse_int().ok_or(\"no\").|",
        &["is_ok", "map_err", "expect"],
        &["is_some"],
    );
    // Through a field, an index and a call.
    has(
        "  let plot = Plot { area: 1.0, name: \"a\" }\n  plot.name.|",
        &["to_upper", "shout"],
        &[],
    );
    has("  let grid = [[1.5]]\n  grid[0][0].|", &["sqrt"], &["push"]);
    has(
        "  [1, 2].map(fn(n) { n.to_string() }).|",
        &["join", "push"],
        &["total"],
    );
    // In a closure, where the type comes from the method around it.
    has(
        "  [\"a\"].each(fn(word) { print(word.|) })",
        &["to_upper"],
        &["abs"],
    );
    // In a string.
    has("  let n = 1\n  print(\"it is {n.|}\")", &["abs"], &[]);
    // A value that nobody knows, and a function, have nothing to offer.
    assert_eq!(names("  nothing.|"), [] as [&str; 0]);
    assert_eq!(names("  let x = \n  x.|"), [] as [&str; 0]);
}

/// While a line is being typed, the code around the cursor makes no sense
/// yet. The completions have to be there anyway.
#[test]
fn on_an_unfinished_line() {
    let plot = "  let plot = Plot { area: 1.0, name: \"a\" }\n";
    for rest in [
        "  plot.|",
        "  let a = plot.|",
        "  let a = plot.ar|",
        "  print(plot.|",
        "  print(plot.|)",
        "  if plot.|",
        "  if plot.| {\n  }",
        "  let a = [plot.|",
        "  let a = 1 + plot.|",
        "  let a = plot.|\n  print(a)",
        "  plot.|\n  print(plot)",
        "  plot.|.to_string()",
        "  plot\n    .|",
        "  print(\"{plot.|",
        "  match plot.| {",
        "  return plot.|",
        "  let a = Plot { area: plot.|",
        "  for x in plot.|",
        "  var other = plot\n  other.| = 2.0",
    ] {
        let (_, items) = complete(&format!("{plot}{rest}"));
        let names = labels(&items);
        assert_eq!(&names[..2], ["area", "name"], "{rest}");
        assert!(names.contains(&"describe"), "{rest}: {names:?}");
    }
    // The rest of a word behind the cursor is replaced too.
    let (text, items) = complete(&format!("{plot}  print(plot.na|xyz)"));
    assert_eq!(chosen(&text, &items, "name"), "print(plot.name|)");
    // A call that already has its `( )` gets only the name.
    let (text, items) = complete(&format!("{plot}  print(plot.desc|(1))"));
    assert_eq!(
        chosen(&text, &items, "describe"),
        "print(plot.describe|(1))"
    );
}

#[test]
fn the_variants_after_the_name_of_an_enum() {
    let (text, items) = complete("  let s = Shape.|");
    assert_eq!(labels(&items), ["Circle", "Square", "Empty"]);
    assert_eq!(items[0]["detail"], "Shape.Circle(Float)");
    assert_eq!(chosen(&text, &items, "Empty"), "let s = Shape.Empty|");
    let (_, items) = complete("  let s: Option<Int> = Option.|");
    assert_eq!(labels(&items), ["Some", "None"]);
    let (_, items) = complete("  match Empty {\n    Shape.Ci|");
    assert_eq!(labels(&items), ["Circle", "Square", "Empty"]);
}

#[test]
fn names_that_can_be_seen() {
    let code = "  let first = 1\n  for round in 0..3 {\n    let inner = \"a\"\n    print(|)\n  }\n  let later = 2";
    let (text, items) = complete(code);
    insta::assert_snapshot!(show(&items));
    let names = labels(&items);
    assert!(!names.contains(&"later"), "it is declared below");
    assert!(!names.contains(&"main"), "nobody calls `main`");
    assert_eq!(chosen(&text, &items, "inner"), "print(inner|)");
    assert_eq!(chosen(&text, &items, "double"), "print(double(|))");
    assert_eq!(chosen(&text, &items, "limit"), "print(limit|)");
    assert_eq!(chosen(&text, &items, "Circle"), "print(Circle(|))");
    assert_eq!(chosen(&text, &items, "Empty"), "print(Empty|)");
    assert_eq!(chosen(&text, &items, "pi"), "print(pi|)");
    assert_eq!(chosen(&text, &items, "Plot"), "print(Plot|)");
}

#[test]
fn names_in_many_places() {
    let names = |code: &str| -> Vec<String> {
        let (_, items) = complete(code);
        labels(&items)
            .iter()
            .map(|label| label.to_string())
            .collect()
    };
    let has = |code: &str, wanted: &[&str]| {
        let names = names(code);
        for name in wanted {
            assert!(
                names.iter().any(|known| known == name),
                "{code}: no `{name}` in {names:?}"
            );
        }
    };
    has("  let a = 1\n  |", &["a", "print", "let", "double"]);
    has("  let a = 1\n  pr|", &["a", "print"]);
    has("  let abc = 1\n  let b = ab|", &["abc"]);
    has("  let abc = 1\n  let b = [1, ab|", &["abc"]);
    has("  let abc = 1\n  print(\"{ab|}\")", &["abc"]);
    has("  let abc = 1\n  if ab| {\n  }", &["abc"]);
    has("  [1].each(fn(item) { print(it|) })", &["item"]);
    has(
        "  match Empty {\n    Circle(radius) => print(ra|),\n    _ => {}\n  }",
        &["radius"],
    );
    has("  let abc = Plot { area: | }", &["limit", "pi"]);
    // A variable hides a function with the same name.
    let (_, items) = complete("  let double = 1\n  print(|)");
    let doubles: Vec<&Value> = items
        .iter()
        .filter(|item| item["label"] == "double")
        .collect();
    assert_eq!(doubles.len(), 1);
    assert_eq!(doubles[0]["detail"], "let double: Int");
}

#[test]
fn types_where_a_type_is_written() {
    for code in ["  let a: |", "  let a: Array<|", "  let f = fn(x: |"] {
        let (_, items) = complete(code);
        let names = labels(&items);
        for wanted in ["Int", "Option", "Plot", "Shape"] {
            assert!(names.contains(&wanted), "{code}: {names:?}");
        }
        assert!(
            !names.contains(&"print") && !names.contains(&"let"),
            "{code}: {names:?}"
        );
    }
    let (_, items) = complete_in("struct A { x: | }\n");
    assert!(labels(&items).contains(&"Float"));
    let (_, items) = complete_in("fn f(a: Int) -> | {}\n");
    assert!(labels(&items).contains(&"Result"));
}

#[test]
fn nothing_where_a_new_name_is_written() {
    for code in [
        "  let |",
        "  let ab|",
        "  var |",
        "  for |",
        "  for it| in [1] {}",
        "  let f = fn(|",
    ] {
        let (_, items) = complete(code);
        assert_eq!(labels(&items), [] as [&str; 0], "{code}");
    }
    for source in [
        "fn |",
        "struct Po|",
        "enum |",
        "fn f(|",
        "struct A { | }",
        "let |",
    ] {
        let (_, items) = complete_in(source);
        assert_eq!(labels(&items), [] as [&str; 0], "{source}");
    }
}

#[test]
fn declarations_outside_of_functions() {
    for source in ["|", "fn main() {}\n\n|\n", "fn main() {}\nst|"] {
        let (_, items) = complete_in(source);
        assert_eq!(labels(&items), ["fn", "struct", "enum", "let"], "{source}");
    }
}

#[test]
fn nothing_in_text_and_comments() {
    for code in [
        "  let a = \"hello |\"",
        "  let a = \"hello.|\"",
        "  let a = \"|",
        "  // a comment |",
        "  // a comment.|",
        "  let a = 1 // then |",
        "  let a = 12|",
        "  let a = 1.5|",
        "  let a = \"{1} and |\"",
    ] {
        let (_, items) = complete(code);
        assert_eq!(labels(&items), [] as [&str; 0], "{code}");
    }
    // Code in a string is code.
    let (_, items) = complete("  let abc = 1\n  let a = \"{|}\"");
    assert!(labels(&items).contains(&"abc"));
    // And so is code after a string.
    let (_, items) = complete("  let abc = \"x\"\n  let a = \"x\" + |");
    assert!(labels(&items).contains(&"abc"));
}

/// An editor without snippets gets plain text.
#[test]
fn without_snippets() {
    let mut editor = Editor::silent();
    editor.request("initialize", json!({ "capabilities": {} }));
    let (text, position) = cursor("fn main() {\n  var xs = [1]\n  xs.|\n}\n");
    editor.open(&text);
    let answer = editor.at("completion", &position);
    let items = answer["items"].as_array().expect("items");
    let push = items
        .iter()
        .find(|item| item["label"] == "push")
        .expect("push");
    assert_eq!(push["textEdit"]["newText"], "push()");
    assert_eq!(push.get("insertTextFormat"), None);
}

#[test]
fn with_emoji_before_the_cursor() {
    let (text, items) = complete("  let żółw = \"🐢\"\n  print(\"💀\" + żółw.|)");
    assert_eq!(
        chosen(&text, &items, "to_upper"),
        "print(\"💀\" + żółw.to_upper()|)"
    );
    let edit = &items
        .iter()
        .find(|item| item["label"] == "to_upper")
        .unwrap()["textEdit"];
    // `  print("💀" + żółw.` is 20 units: the emoji counts twice, and each
    // letter of the name once.
    assert_eq!(edit["range"]["start"]["character"], 20);
}
