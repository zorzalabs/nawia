//! Values as text.

use nawia_interp::Ending;

use crate::{gives, output, run_source};

#[test]
fn simple_values() {
    gives(&[
        ("\"as it is: \\\"\\n\\\"\"", "as it is: \"\n\""),
        (
            "\"{1} {2.0} {true} {\"a{\"b\"}\"} {()}\"",
            "1 2.0 true ab ()",
        ),
        ("\"żółw 🐢\"", "żółw 🐢"),
    ]);
}

#[test]
fn an_error_from_main() {
    let ran = run_source("fn main() -> Result<Unit, String> {\n  Err(\"no luck\")\n}\n");
    assert_eq!(ran.ending, Ending::Failed("no luck".to_string()));
    assert_eq!(
        output("fn main() -> Result<Unit, String> {\n  Ok(())\n}\n"),
        ""
    );
}

#[test]
fn values_inside_of_others() {
    gives(&[
        ("[\"a\", \"b\"]", "[\"a\", \"b\"]"),
        (r#"["\"\\\n\t\r\0\{"]"#, r#"["\"\\\n\t\r\0{"]"#),
        ("[[1.0], []]", "[[1.0], []]"),
        ("Some(Some(\"x\"))", "Some(Some(\"x\"))"),
        ("[Some(1), None]", "[Some(1), None]"),
        ("[(), ()]", "[(), ()]"),
    ]);
    let source = "
struct Point { x: Float, y: Float }
struct Named { name: String, at: Option<Point> }
enum Shape { Circle(Point, Float), Empty }

fn check(n: Int) -> Result<Shape, String> {
  if n == 0 { Err(\"none\") } else { Ok(Circle(Point { y: 2.0, x: 1.0 }, 3.0)) }
}

fn main() {
  print(Named { name: \"a\", at: Some(Point { x: 0.0, y: -0.0 }) })
  print([check(0), check(1)])
  print(Empty)
}
";
    assert_eq!(
        output(source),
        "Named { name: \"a\", at: Some(Point { x: 0.0, y: -0.0 }) }\n\
         [Err(\"none\"), Ok(Circle(Point { x: 1.0, y: 2.0 }, 3.0))]\n\
         Empty\n"
    );
}

/// A type with its own `to_string` uses it everywhere, and its text has no
/// quotes.
#[test]
fn own_to_string() {
    let source = "
struct Money { cents: Int }
struct Order { item: String, price: Money }
enum Light { Red, Green }

fn to_string(money: Money) -> String {
  \"{money.cents / 100}.{money.cents % 100 / 10}{money.cents % 10} zł\"
}

fn to_string(light: Light) -> String {
  match light { Red => \"stop\", Green => \"go\" }
}

fn failed() -> Result<Int, Money> { Err(Money { cents: 5 }) }

fn main() -> Result<Unit, Money> {
  let price = Money { cents: 1250 }
  print(price)
  print(\"pay {price} now\")
  print(price.to_string() + \"!\")
  print([price, price])
  print(Some(price))
  print(Order { item: \"tea\", price: price })
  print(\"{[Some(Red)]} {Green}\")
  print(failed())
  Err(price)
}
";
    let ran = run_source(source);
    let wanted = "12.50 zł
pay 12.50 zł now
12.50 zł!
[12.50 zł, 12.50 zł]
Some(12.50 zł)
Order { item: \"tea\", price: 12.50 zł }
[Some(stop)] go
Err(0.05 zł)
";
    assert_eq!(ran.output, wanted);
    assert_eq!(ran.ending, Ending::Failed("12.50 zł".to_string()));
}

/// Each value becomes text before the next one is worked out.
#[test]
fn own_to_string_runs_in_order() {
    let source = "
struct Loud { n: Int }

fn to_string(loud: Loud) -> String {
  print(\"text of {loud.n}\")
  \"{loud.n}\"
}

fn make(n: Int) -> Loud {
  print(\"make {n}\")
  Loud { n: n }
}

fn main() {
  print(\"{make(1)} {make(2)}\")
}
";
    assert_eq!(
        output(source),
        "make 1\ntext of 1\nmake 2\ntext of 2\n1 2\n"
    );
}
