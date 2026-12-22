//! Hover, go to definition and the outline.

use serde_json::{Value, json};

use crate::editor::{Editor, cursor, text_at};

const SHAPES: &str = r#"/// A place on the plane.
struct Point { x: Float, y: Float }

// An ordinary comment is not documentation.

/// What can be drawn.
/// Circles have a centre and a radius.
enum Shape { Circle(Point, Float), Empty }

/// How much bigger everything is drawn.
let scale = 2.0

/// The size of the inside of a shape.
fn area(shape: Shape) -> Float {
  match shape {
    Circle(_, r) => pi * r * r * scale,
    Empty => 0.0,
  }
}

fn main() {
  let origin = Point { x: 0.0, y: 0.0 }
  var shapes = [Circle(origin, 1.0)]
  shapes.push(Empty)
  for shape in shapes {
    print(shape.area().round())
  }
  let sizes = ["żółw 🐢": origin.x]
  for (name, size) in sizes.entries() {
    print("{name}: {size}")
  }
  let first: Option<MapEntry<String, Float>> = sizes.entries().first()
  print(first)
}
"#;

/// The text of a hover with the cursor at the `|` in `find`, which is a
/// piece of the program with a `|` in it.
fn hover(editor: &mut Editor, find: &str) -> String {
    let (piece, _) = cursor(find);
    let start = SHAPES.find(&piece).unwrap_or_else(|| panic!("{piece}"));
    let offset = start + find.find('|').expect("a cursor");
    let position = crate::editor::position(SHAPES, offset);
    let answer = editor.at("hover", &position);
    if answer.is_null() {
        return format!("{find}  →  nothing\n");
    }
    assert_eq!(answer["contents"]["kind"], "markdown");
    let name = text_at(SHAPES, &answer["range"]);
    format!(
        "{find}  →  on `{name}`:\n{}\n",
        answer["contents"]["value"].as_str().unwrap()
    )
}

#[test]
fn hover_shows_types_and_documentation() {
    let mut editor = Editor::new();
    assert_eq!(editor.open(SHAPES), [] as [Value; 0]);
    let places = [
        "let ori|gin",
        "var |shapes",
        "shape: |Shape",
        "fn area(sha|pe",
        "print(shape.ar|ea()",
        "fn |area",
        "Circle(|_, r) =>",
        "Circle(_, |r) =>",
        "|Circle(_, r) =>",
        "|pi * r",
        "r * sca|le",
        "Point { |x: 0.0",
        "= |Point {",
        "shapes.pu|sh",
        "for sha|pe in",
        ".rou|nd()",
        "pri|nt(shape",
        "origin.|x]",
        "for (na|me, size)",
        "{si|ze}",
        "sizes.entr|ies() {",
        "Opt|ion<MapEntry",
        "<Map|Entry<",
        "Entry<Str|ing",
        ".fir|st()",
        "-> Flo|at {",
        "fn ma|in",
        // Right behind a name.
        "let first|:",
        // Nothing to say about these.
        "ma|tch shape",
        "0|.0, y",
        "An ordinary com|ment",
        "\"{name}|: ",
    ];
    let all: Vec<String> = places
        .iter()
        .map(|place| hover(&mut editor, place))
        .collect();
    insta::assert_snapshot!(all.join("\n"));
}

#[test]
fn hover_on_broken_code() {
    let mut editor = Editor::new();
    let marked = "struct Point { x: Float }\nfn main() {\n  let p = Point { x: 1.0 }\n  let q = p|.x +\n  print(p.y, q,\n}\n";
    let (_, answer) = editor.open_at("hover", marked);
    assert_eq!(answer["contents"]["value"], "```nawia\nlet p: Point\n```");
}

/// Where the definition of the name at the `|` is, as the text there.
fn definition(marked: &str) -> Option<(String, Value)> {
    let mut editor = Editor::new();
    let (text, answer) = editor.open_at("definition", marked);
    if answer.is_null() {
        return None;
    }
    assert_eq!(answer["uri"], crate::editor::URI);
    let range = answer["range"].clone();
    Some((text_at(&text, &range).to_string(), range["start"].clone()))
}

#[test]
fn definition_goes_to_the_declaration() {
    let at = |line: u64, character: u64| json!({ "line": line, "character": character });
    let source = |code: &str| {
        format!(
            "struct Point {{ x: Float }}\nenum Shape {{ Dot(Point), Empty }}\nlet big = 10\n\
             fn twice(n: Int) -> Int {{ n * 2 }}\nfn main() {{\n{code}\n}}\n"
        )
    };
    let found = |code: &str| definition(&source(code)).unwrap_or_else(|| panic!("{code}"));
    assert_eq!(
        found("  let a = 1\n  print(|a)"),
        ("a".to_string(), at(5, 6))
    );
    assert_eq!(found("  print(tw|ice(1))"), ("twice".to_string(), at(3, 3)));
    assert_eq!(
        found("  print(1.twi|ce())"),
        ("twice".to_string(), at(3, 3))
    );
    assert_eq!(found("  print(bi|g)"), ("big".to_string(), at(2, 4)));
    assert_eq!(
        found("  let p = Po|int { x: 1.0 }"),
        ("Point".to_string(), at(0, 7))
    );
    assert_eq!(
        found("  let p = Point { |x: 1.0 }"),
        ("x".to_string(), at(0, 15))
    );
    assert_eq!(
        found("  let p = Point { x: 1.0 }\n  print(p.|x)"),
        ("x".to_string(), at(0, 15))
    );
    assert_eq!(
        found("  let s = Do|t(Point { x: 1.0 })"),
        ("Dot".to_string(), at(1, 13))
    );
    assert_eq!(
        found("  let s = Sha|pe.Empty"),
        ("Shape".to_string(), at(1, 5))
    );
    assert_eq!(
        found("  let s = Shape.Emp|ty"),
        ("Empty".to_string(), at(1, 25))
    );
    assert_eq!(
        found("  let s: Option<Sha|pe> = None"),
        ("Shape".to_string(), at(1, 5))
    );
    // The nearest one of two with the same name.
    let hidden = "  let a = 1\n  if true {\n    let a = 2\n    print(a|)\n  }";
    assert_eq!(found(hidden), ("a".to_string(), at(7, 8)));
    // A parameter of a closure, and a name from a pattern.
    assert_eq!(
        found("  [1].each(fn(item) { print(it|em) })"),
        ("item".to_string(), at(5, 14))
    );
    let pattern = "  match Some(1) {\n    Some(n) => print(|n),\n    None => {}\n  }";
    assert_eq!(found(pattern), ("n".to_string(), at(6, 9)));
    // On the declaration itself.
    assert_eq!(
        found("  let he|re = 1\n  print(here)"),
        ("here".to_string(), at(5, 6))
    );
}

#[test]
fn the_library_has_no_definition_in_the_file() {
    for code in [
        "  pri|nt(1)",
        "  print([1].len|gth())",
        "  print(p|i)",
        "  let n: In|t = 1",
        "  print(So|me(1))",
        "  pr|int(1) // comment",
        "  print(1) // com|ment",
    ] {
        let marked = format!("fn main() {{\n{code}\n}}\n");
        let found = definition(&marked);
        assert_eq!(found, None, "{code}");
    }
}

#[test]
fn definition_with_emoji_before_it() {
    let marked = "fn main() {\n  let żółw = \"🐢\"; let x = \"💀\" + żół|w\n}\n";
    let (name, start) = definition(marked).expect("the variable is declared");
    assert_eq!(name, "żółw");
    assert_eq!(start, json!({ "line": 1, "character": 6 }));
}

#[test]
fn the_outline_of_a_file() {
    let mut editor = Editor::new();
    editor.open(SHAPES);
    let params = json!({ "textDocument": { "uri": crate::editor::URI } });
    let symbols = editor.request("textDocument/documentSymbol", params);
    let mut out = String::new();
    fn show(symbols: &Value, indent: usize, out: &mut String) {
        for symbol in symbols.as_array().expect("a list") {
            let name = symbol["name"].as_str().expect("a name");
            assert_eq!(text_at(SHAPES, &symbol["selectionRange"]), name);
            let all = text_at(SHAPES, &symbol["range"]);
            let first = all.lines().next().unwrap_or_default();
            let lines = all.lines().count();
            *out += &format!(
                "{:indent$}{name} (kind {}, {lines} line{}): {first}\n",
                "",
                symbol["kind"],
                if lines == 1 { "" } else { "s" },
            );
            show(&symbol["children"], indent + 2, out);
        }
    }
    show(&symbols, 0, &mut out);
    insta::assert_snapshot!(out);
}

#[test]
fn the_outline_of_a_broken_file() {
    let mut editor = Editor::new();
    editor.open("struct { x: Int }\nfn (a: Int) {}\nenum Shape { , Dot }\nfn ok() {\n");
    let params = json!({ "textDocument": { "uri": crate::editor::URI } });
    let symbols = editor.request("textDocument/documentSymbol", params);
    let names: Vec<&str> = (symbols.as_array().expect("a list").iter())
        .map(|symbol| symbol["name"].as_str().expect("a name"))
        .collect();
    assert!(names.contains(&"ok"), "{names:?}");
    assert!(names.iter().all(|name| !name.is_empty()), "{names:?}");
}
