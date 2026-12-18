//! Strings: joining, comparing, text of values, and the texts of panics.

use crate::engine::{both, output, panic_message};

#[test]
fn literals_and_joining() {
    let source = body!(
        r#"  let name = "Nawia"
  print(name)
  print("")
  print("a" + "b" + name + "")
  print("żółć 💀 \u{1F480} tab\there \"quoted\" \\ \{braces\}")
  var long = "ab"
  for _ in 0..12 { long += long }
  print(long + "!")
  print(name == "Nawia")
  print(name != "Nawia")
  print("" == "")"#
    );
    let seen = output(source);
    assert!(seen.starts_with("Nawia\n\nabNawia\nżółć 💀 💀 tab\there"));
    assert!(seen.ends_with("abab!\ntrue\nfalse\ntrue\n"));
}

#[test]
fn order() {
    let words = ["", "a", "ab", "b", "B", "ż", "z", "💀", "abc", "a\u{0}"];
    let mut code = String::new();
    for a in words {
        for b in words {
            for op in ["<", "<=", ">", ">=", "==", "!="] {
                code.push_str(&format!("  print(\"{a}\" {op} \"{b}\")\n"));
            }
        }
    }
    output(body!(code));
}

#[test]
fn interpolation() {
    let source = "
fn loud(text: String) -> String {
  print(\"working on {text}\")
  text + \"!\"
}

fn main() {
  let n = 42
  let f = 0.1 + 0.2
  print(\"{n} {f} {true} {()} {\"text\"} {-n} {1.0} {1e100}\")
  print(\"{loud(\"a\")}{loud(\"b\")}\")
  print(\"{\"inner {n + 1} {\"deeper {n * 2}\"}\"} outside\")
  print(\"\")
  print(\"{n}\")
  print(\"{\"\"}\")
  print(n.to_string() + f.to_string() + true.to_string() + ().to_string())
  print(\"x\".to_string())
  print((-9223372036854775807).to_string())
}
";
    let wanted = "\
42 0.30000000000000004 true () text -42 1.0 1e100
working on a
working on b
a!b!
inner 43 deeper 84 outside

42

420.30000000000000004true()
x
-9223372036854775807
";
    assert_eq!(output(source), wanted);
}

#[test]
fn constants() {
    let source = "
let greeting = \"hello\"
let other = greeting

fn main() {
  print(greeting + \" \" + other)
}
";
    assert_eq!(output(source), "hello hello\n");
}

/// Text that is longer than the memory which every program starts with.
#[test]
fn long_text() {
    let source = body!(
        "  var text = \"0123456789\"
  for _ in 0..14 { text += text }
  print(text)
  print(\"{text}{text}\" == text + text)"
    );
    let seen = output(source);
    assert_eq!(seen.len(), 10 * (1 << 14) + 1 + 5);
}

#[test]
fn panics_with_text_that_is_known() {
    for message in [
        "it broke",
        "",
        "first line\\nsecond line\\n\\nlast line",
        "\\nonly more lines",
        "tab\\there and \\u{1b}[31m colours",
    ] {
        let seen = both(body!(format!("  print(1)\n  panic(\"{message}\")")));
        assert_eq!(seen.code, 101);
    }
}

#[test]
fn panics_with_text_of_the_program() {
    for message in [
        "it broke",
        "",
        "first line\\nsecond line   \\n\\n   last line  ",
        "\\nonly more lines",
        "ends with a newline\\n",
        "   ",
        "tab\\there, \\u{1b}[31m colours, \\u{7f} \\u{85} \\u{200b} \\u{202e} \\u{2066} \\u{feff} \\r \\0",
        "wide 💀 and żółć, and a very long line that would be wrapped if the compiler had written it by itself, which it didn't\\nand one more very long line that would be wrapped if the compiler had written it by itself, which it didn't",
    ] {
        let source = format!(
            "fn main() {{\n  let text = \"{message}\"\n  let n = 5\n  panic(\"{{text}}\")\n}}\n"
        );
        let first = panic_message(&source);
        let source =
            format!("fn main() {{\n  let n = 5\n  panic(\"{{n}}: \" + \"{message}\")\n}}\n");
        let second = panic_message(&source);
        assert!(first.starts_with("panic:") && second.starts_with("panic: 5:"));
    }
}
