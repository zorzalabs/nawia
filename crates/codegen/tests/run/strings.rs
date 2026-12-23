//! Strings: joining, comparing, text of values, and the texts of panics.

use crate::engine::{both, output, panic_message, texts};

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

/// The compiled program has its own search for one text in another, which
/// jumps over places that can't fit. So every short text is searched for in
/// every text that is a bit longer: over two letters, where the same bytes
/// come again and again, and over letters of one, two and four bytes.
#[test]
fn searching() {
    let source = r#"
// The text with this number: all texts of these letters have one.
fn text(number: Int, letters: Array<String>) -> String {
  var text = ""
  var rest = number
  while rest > 0 {
    text += letters[(rest - 1) % letters.length()]
    rest = (rest - 1) / letters.length()
  }
  text
}

fn search(letters: Array<String>, texts: Int, others: Int) -> Int {
  var sum = 0
  for number in 0..texts {
    let all = text(number, letters)
    for other_number in 0..others {
      let other = text(other_number, letters)
      if all.contains(other) { sum += 1 }
      sum += all.index_of(other).unwrap_or(-7)
      let pieces = all.split(other)
      sum += pieces.length() * 3 + pieces.join("+").length()
      sum += all.replace(other, "<>").length()
      if all.starts_with(other) { sum += 5 }
      if all.ends_with(other) { sum += 11 }
      sum = sum * 31 % 1000000007
    }
  }
  sum
}

fn main() {
  print(search(["a", "b"], 400, 62))
  print(search(["a", "ż", "💀"], 150, 40))
  print(search(["ab", "c", "abc", "b"], 200, 40))
  let line = "one, two,, three, , four,"
  print(line.split(", "))
  print(line.split(","))
  print(line.replace(", ", "|"))
  print(line.index_of("three"))
  print("aaaa".split("aa"))
  print("żółw i żółć".index_of("żółć"))
  print("".split("x"))
  print("".contains(""))
  print("abc".index_of(""))
}
"#;
    let wanted_end = "[\"one\", \"two,\", \"three\", \"\", \"four,\"]\n\
                      [\"one\", \" two\", \"\", \" three\", \" \", \" four\", \"\"]\n\
                      one|two,|three||four,\nSome(11)\n[\"\", \"\", \"\"]\nSome(7)\n\
                      [\"\"]\ntrue\nSome(0)\n";
    let seen = output(source);
    assert!(seen.ends_with(wanted_end), "{seen}");
}

/// The compiled program writes the digits of an Int itself. So every number
/// of digits is tried, and the largest and the smallest Int.
#[test]
fn ints_as_text() {
    let mut numbers = vec![i64::MAX, i64::MIN, i64::MIN + 1];
    let mut power: i64 = 1;
    for _ in 0..19 {
        numbers.extend([power - 1, power, power + 1, -power, 1 - power, -power - 1]);
        power = power.saturating_mul(10);
    }
    let mut code = String::new();
    let mut wanted = String::new();
    for n in numbers {
        code.push_str(&format!(
            "  print(\"{{{n}}}|{{[{n}]}}|\" + ({n}).to_string())\n"
        ));
        wanted.push_str(&format!("{n}|[{n}]|{n}\n"));
    }
    assert_eq!(output(body!(code)), wanted);
}

/// Text grows in an object, and a String is made of it at the end. The next
/// text uses the same object again. Without that, each `"{n}"` leaves two
/// dead objects behind, and a program that builds many Strings is slow.
#[test]
fn text_grows_in_the_same_object_again() {
    let source = body!(
        r#"  var total = 0
  for n in 0..20000 {
    total += "w{n}".length() + "{n}: {n * 2} and {true}".length()
  }
  print(total)
  print([1, 2, 3].to_string() + "{[1.5]}" + ["a", "b"].join(", "))"#
    );
    assert_eq!(texts(source), 1);
}

/// Code inside of a `"{...}"` can build text of its own, so several texts
/// grow at the same time. Each of them is used again.
#[test]
fn texts_inside_of_texts_are_used_again() {
    let source = r#"
struct Money { cents: Int }

fn to_string(money: Money) -> String {
  "{money.cents / 100}.{money.cents % 100} zł"
}

fn label(money: Money) -> String {
  "<{money}>"
}

fn main() {
  var total = 0
  for n in 0..5000 {
    total += "{label(Money { cents: n })} and {Money { cents: n + 1 }}".length()
  }
  print(total)
  print("{label(Money { cents: 1250 })} and {Money { cents: 99 }}")
}
"#;
    assert_eq!(texts(source), 3);
}

/// Only a few texts wait for their next use, and only short ones. So what
/// was needed once is not held for the rest of the program.
#[test]
fn long_and_deep_texts_are_not_kept() {
    let deep = r#"
fn nest(depth: Int) -> String {
  if depth == 0 { "x" } else { "({nest(depth - 1)})" }
}

fn main() {
  print(nest(50))
  print(nest(50).length())
}
"#;
    // 50 the first time. The second time 8 of them are still there.
    assert_eq!(texts(deep), 50 + 42);
    let long = body!(
        r#"  var big = "0123456789"
  for _ in 0..10 { big += big }
  var total = 0
  for _ in 0..100 {
    total += "{big}{big}".length() + "{total}".length()
  }
  print(total)"#
    );
    // One for each long text, and one for all the short ones.
    assert_eq!(texts(long), 101);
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

/// The methods count characters, and a character can take up to four bytes.
#[test]
fn methods() {
    let source = r#"
fn main() {
  let plain = "hello"
  let mixed = "zażółć 💀 gęślą"
  let empty = ""
  print([plain.length(), mixed.length(), empty.length(), "💀".length()])
  print([plain.is_empty(), empty.is_empty()])
  print(plain.chars())
  print(mixed.chars())
  print(empty.chars())
  print(mixed.chars().length())
  print([plain.slice(1, 3), plain.slice(0, 5), plain.slice(5, 5), plain.slice(0, 0), empty.slice(0, 0)])
  print([mixed.slice(0, 6), mixed.slice(7, 8), mixed.slice(9, 14), mixed.slice(2, 4)])
  print([plain.contains("ell"), plain.contains(""), plain.contains("hello"), plain.contains("hello!"), plain.contains("lo"), plain.contains("x"), empty.contains(""), empty.contains("a")])
  print([mixed.contains("💀"), mixed.contains("żółć"), mixed.contains("zolc")])
  print([plain.starts_with("he"), plain.starts_with(""), plain.starts_with("hello"), plain.starts_with("hello!"), plain.starts_with("el")])
  print([plain.ends_with("lo"), plain.ends_with(""), plain.ends_with("hello"), plain.ends_with("!hello"), plain.ends_with("ll"), mixed.ends_with("ślą")])
  print(["12".parse_int(), "-7".parse_int(), "+7".parse_int(), "".parse_int(), " 1".parse_int(), "1.5".parse_int(), "9223372036854775807".parse_int(), "9223372036854775808".parse_int(), "-9223372036854775808".parse_int(), "12a".parse_int(), "0x10".parse_int(), "1_000".parse_int(), "007".parse_int(), "-".parse_int()])
  print(["1.5".parse_float(), "-1.5e3".parse_float(), "7".parse_float(), "".parse_float(), ".5".parse_float(), "1.".parse_float(), "inf".parse_float(), "NaN".parse_float(), "1e999".parse_float(), " 1".parse_float(), "1.2.3".parse_float(), "0.1".parse_float(), "1e-320".parse_float(), "+2.5E2".parse_float()])
  print(["a".code_point(), "ż".code_point(), "€".code_point(), "💀".code_point(), "\u{10ffff}".code_point(), "\0".code_point(), "abc".code_point(), "\u{7f}".code_point(), "\u{80}".code_point(), "\u{7ff}".code_point(), "\u{800}".code_point(), "\u{ffff}".code_point(), "\u{10000}".code_point()])
  var long = "ab"
  for _ in 0..12 { long = long + long }
  print([long.length(), long.slice(8000, 8192).length(), long.chars().length()])
  print(long.contains("ba" + "ab") && !long.contains("aa"))
  print((long + "7").slice(8190, 8193).parse_int())
}
"#;
    let wanted = "\
[5, 14, 0, 1]
[false, true]
[\"h\", \"e\", \"l\", \"l\", \"o\"]
[\"z\", \"a\", \"ż\", \"ó\", \"ł\", \"ć\", \" \", \"💀\", \" \", \"g\", \"ę\", \"ś\", \"l\", \"ą\"]
[]
14
[\"el\", \"hello\", \"\", \"\", \"\"]
[\"zażółć\", \"💀\", \"gęślą\", \"żó\"]
[true, true, true, false, true, false, true, false]
[true, true, false]
[true, true, true, false, false]
[true, true, true, false, false, true]
[Some(12), Some(-7), Some(7), None, None, None, Some(9223372036854775807), None, Some(-9223372036854775808), None, None, None, Some(7), None]
[Some(1.5), Some(-1500.0), Some(7.0), None, None, None, None, None, None, None, None, Some(0.1), Some(1e-320), Some(250.0)]
[97, 380, 8364, 128128, 1114111, 0, 97, 127, 128, 2047, 2048, 65535, 65536]
[8192, 192, 8192]
false
None
";
    assert_eq!(output(source), wanted);
}

#[test]
fn methods_that_stop_the_program() {
    for (code, title, label) in [
        (
            "\"zażółć\".slice(2, 7)",
            "there is no slice from 2 to 7",
            "the String has 6 characters",
        ),
        (
            "\"a\".slice(1, 0)",
            "there is no slice from 1 to 0",
            "the String has 1 character\n",
        ),
        (
            "\"\".slice(-1, 0)",
            "there is no slice from -1 to 0",
            "the String is empty",
        ),
        (
            "\"a\".code_point() + \"\".code_point()",
            "an empty String has no code point",
            "the String is empty",
        ),
    ] {
        let message = panic_message(body!(format!("  print({code})")));
        assert!(
            message.contains(title) && message.contains(label),
            "{message}"
        );
    }
}
