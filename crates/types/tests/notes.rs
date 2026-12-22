//! The notes for editors: what each name stands for, and what can be
//! written at the cursor.

use nawia_diagnostics::SourceFile;
use nawia_syntax::parse;
use nawia_types::notes::{Analysis, CURSOR, Cursor, Variable, What};
use nawia_types::{Options, analyze, check};

fn notes(source: &str) -> Analysis {
    analyze(source, &parse(source), Options::default())
}

/// Every name with a known meaning, one on each line.
fn show(source: &str) -> String {
    let file = SourceFile::new("test.nwa", source);
    let analysis = notes(source);
    let place = |offset: usize| {
        let position = file.position(offset);
        format!("{}:{}", position.line, position.column)
    };
    let mut out = String::new();
    for note in &analysis.uses {
        let what = match &note.what {
            What::Variable(variable) => format!(
                "{:?} {}: {}, declared at {}",
                variable.kind,
                variable.name,
                analysis.show(&variable.ty),
                place(variable.declared.start)
            ),
            What::Function(id) => analysis.signature(*id),
            What::Constant(id) => {
                let constant = &analysis.constants[id.0];
                format!("let {}: {}", constant.name, analysis.show(&constant.ty))
            }
            What::Struct(id) => format!("struct {}", analysis.structs()[id.0].name),
            What::Enum(id) => format!("enum {}", analysis.enums()[id.0].name),
            What::Variant(owner, index) => {
                let (of, name, types, declared) = analysis.variant(*owner, *index);
                let declared = declared.map_or("the library".to_string(), |span| place(span.start));
                format!("{of}.{name}({}), declared at {declared}", types.join(", "))
            }
            What::Field(id, index) => {
                let of = &analysis.structs()[id.0];
                let field = &of.fields[*index];
                format!("{}.{}: {}", of.name, field.name, analysis.show(&field.ty))
            }
            What::EntryPart(entry, index) => {
                format!("{}.{}", analysis.show(entry), ["key", "value"][*index])
            }
            What::Method(method, on) => format!(
                "{}.{}: {}",
                analysis.show(on),
                method.name(),
                analysis.method_type(*method, on)
            ),
            What::BuiltIn(function) => format!("built-in {}", function.name()),
            What::Pi => "built-in pi".to_string(),
            What::BuiltInType(name) => format!("built-in type {name}"),
        };
        let code = file.slice(note.span);
        out += &format!("{:>5}  {code:<10} {what}\n", place(note.span.start));
    }
    out
}

const SHAPES: &str = r#"struct Point { x: Float, y: Float }

enum Shape { Circle(Point, Float), Empty }

let unit = 1.0

fn area(shape: Shape) -> Float {
  match shape {
    Circle(_, r) => pi * r * r * unit,
    Shape.Empty => 0.0,
  }
}

fn to_string(point: Point) -> String { "({point.x}, {point.y})" }

fn main() {
  let origin = Point { x: 0.0, y: 0.0 }
  var shapes = [Circle(origin, 2.0)]
  shapes.push(Empty)
  var total = 0.0
  for shape in shapes {
    total += shape.area()
  }
  let sizes = ["small": 1]
  for (name, size) in sizes.entries() {
    print("{name}: {size}")
  }
  let first = sizes.entries()[0].key
  let twice = shapes.map(fn(s) { area(s) * 2.0 })
  print(origin.to_string())
  match origin {
    Point { x, y: up } => print(max(total, x + up).round().to_string() + first),
  }
  let maybe: Option<Int> = Some(twice.length())
  print(maybe)
}
"#;

#[test]
fn every_name_has_its_meaning() {
    assert_eq!(
        check(SHAPES, &parse(SHAPES), Options::default()).diagnostics,
        []
    );
    insta::assert_snapshot!(show(SHAPES));
}

/// A program in an editor is broken most of the time. The names around the
/// mistakes still have to be known.
#[test]
fn a_broken_program_has_notes_too() {
    let source = "struct Point { x: Float }\n\
                  fn main() {\n  let p = Point { x: 1.0 }\n  let q = p.x +\n  print(p.y, q, wrong)\n  let n: Int = p\n}\n\
                  fn other(p: Point) -> Missing { p.x.sqrt( }\n";
    insta::assert_snapshot!(show(source));
}

/// The same messages as `check`, in the same order.
#[test]
fn the_messages_are_those_of_check() {
    for source in [
        SHAPES,
        "fn main() { let x = y + }",
        "fn f() -> Int { \"a\" }",
    ] {
        let checked = check(source, &parse(source), Options::default());
        assert_eq!(notes(source).diagnostics, checked.diagnostics);
    }
}

#[test]
fn the_name_at_a_place() {
    let source = "fn main() {\n  let ab = 1\n  print(ab+ab)\n}\n";
    let analysis = notes(source);
    let name = |offset: usize| {
        let note = analysis.at(offset)?;
        Some((note.span.start, &source[note.span.start..note.span.end]))
    };
    let first = source.find("ab+").expect("it is there");
    assert_eq!(name(first), Some((first, "ab")));
    assert_eq!(name(first + 1), Some((first, "ab")));
    // Right behind a name still counts.
    assert_eq!(name(first + 2), Some((first, "ab")));
    assert_eq!(name(first + 3), Some((first + 3, "ab")));
    assert_eq!(name(first + 5), Some((first + 3, "ab")));
    assert_eq!(name(source.find("let").expect("it is there")), None);
    assert_eq!(name(9999), None);
}

/// What the checker says about the place of the `|`.
fn cursor(source: &str) -> (Analysis, Cursor) {
    let source = source.replace('|', CURSOR);
    let analysis = notes(&source);
    let cursor = analysis
        .cursor
        .clone()
        .expect("the checker finds the cursor");
    (analysis, cursor)
}

fn after_dot(source: &str) -> String {
    match cursor(source) {
        (analysis, Cursor::AfterDot { ty, .. }) => analysis.show(&ty),
        (_, other) => panic!("{other:?}"),
    }
}

fn names(source: &str) -> Vec<String> {
    let (analysis, cursor) = cursor(source);
    let Cursor::Name(variables) = cursor else {
        panic!("{cursor:?}");
    };
    let show = |variable: &Variable| format!("{}: {}", variable.name, analysis.show(&variable.ty));
    let mut names: Vec<String> = variables.iter().map(show).collect();
    names.sort();
    names
}

#[test]
fn the_type_before_a_dot() {
    let point = "struct Point { x: Float }\n";
    let in_main = |code: &str| format!("{point}fn main() {{\n{code}\n}}\n");
    assert_eq!(
        after_dot(&in_main("  let p = Point { x: 1.0 }\n  p.|")),
        "Point"
    );
    assert_eq!(
        after_dot(&in_main("  let xs = [1, 2]\n  print(xs.|)")),
        "Array<Int>"
    );
    assert_eq!(
        after_dot(&in_main("  let m = [\"a\": 1.5]\n  let n = m.|")),
        "Map<String, Float>"
    );
    assert_eq!(
        after_dot(&in_main("  let xs = [Point { x: 1.0 }]\n  xs[0].x.|")),
        "Float"
    );
    assert_eq!(
        after_dot(&in_main("  \"a b\".split(\" \").|")),
        "Array<String>"
    );
    // A call that is being typed, and one with a value after it.
    assert_eq!(after_dot(&in_main("  let xs = [1]\n  xs.|(")), "Array<Int>");
    assert_eq!(
        after_dot(&in_main("  var xs = [1]\n  xs.|(2)")),
        "Array<Int>"
    );
    // The line below is read as a part of the same expression.
    assert_eq!(
        after_dot(&in_main("  let xs = [1]\n  xs.|\n  print(xs)")),
        "Array<Int>"
    );
    // The place of a change.
    assert_eq!(
        after_dot(&in_main("  var p = Point { x: 1.0 }\n  p.| = 2.0")),
        "Point"
    );
    // The type is decided only further down.
    assert_eq!(
        after_dot(&in_main("  var xs = []\n  xs.|\n  xs.push(\"a\")")),
        "Array<String>"
    );
    assert_eq!(
        after_dot(&in_main(
            "  for (k, v) in [1: true].entries() {\n    v.|\n  }"
        )),
        "Bool"
    );
    // Nobody knows.
    assert_eq!(after_dot(&in_main("  nothing.|")), "_");
}

#[test]
fn the_variables_at_a_place() {
    let source = "let limit = 10\n\
                  fn run(count: Int, name: String) -> Int {\n  \
                    let first = 1\n  \
                    for i in 0..count {\n    \
                      let inner = [i]\n    \
                      let count = \"hidden\"\n    \
                      |\n  \
                    }\n  \
                    let later = 2\n  \
                    first\n\
                  }\n";
    assert_eq!(
        names(source),
        [
            "count: String",
            "first: Int",
            "i: Int",
            "inner: Array<Int>",
            "name: String"
        ]
    );
    let source = "fn f(xs: Array<Option<Float>>) {\n  \
                    xs.each(fn(x) {\n    \
                      match x {\n      \
                        Some(found) if found > 0.0 => print(| + 1.0),\n      \
                        _ => {}\n    \
                      }\n  \
                    })\n\
                  }\n";
    assert_eq!(
        names(source),
        [
            "found: Float",
            "x: Option<Float>",
            "xs: Array<Option<Float>>"
        ]
    );
    // The name that is being declared can't be seen in its own value.
    assert_eq!(
        names("fn main() {\n  let a = 1\n  let b = |\n}\n"),
        ["a: Int"]
    );
    // A constant has no variables around it.
    assert_eq!(names("let a = |\n"), [] as [&str; 0]);
    // As what is called.
    assert_eq!(names("fn main() {\n  let a = 1\n  |(a)\n}\n"), ["a: Int"]);
}

/// Without an editor, the checker writes nothing down.
#[test]
fn a_cursor_in_a_normal_check_is_an_unknown_name() {
    let source = format!("fn main() {{\n  print({CURSOR})\n}}\n");
    let checked = check(&source, &parse(&source), Options::default());
    assert_eq!(checked.diagnostics.len(), 1);
}
