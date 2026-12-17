//! Runs the examples of the documents.

use crate::output;

const SPEC: &str = include_str!("../../../../docs/SPEC.md");

/// The example in the specification that contains this code.
fn example(code: &str) -> &'static str {
    let blocks = SPEC.split("```nawia\n").skip(1);
    let mut blocks = blocks.map(|block| block.split("```").next().unwrap_or(""));
    blocks.find(|block| block.contains(code)).expect(code)
}

/// In these examples, a comment behind each `print` says what it writes.
#[test]
fn comments_are_right() {
    for (code, call) in [
        ("fn copies()", "copies()"),
        ("fn pay(", "pay(Money { cents: 1250 })"),
    ] {
        let source = example(code);
        let prints = source.lines().filter(|line| line.contains("print("));
        let wanted: Vec<&str> = prints
            .map(|line| line.split("// ").nth(1).expect("a comment").trim())
            .collect();
        let found = output(&format!("{source}\nfn main() {{ {call} }}\n"));
        assert_eq!(found.lines().collect::<Vec<_>>(), wanted);
    }
}

#[test]
fn whole_programs() {
    assert_eq!(
        output(example("print(\"total: {total}\")")),
        "total: 24.56636\n"
    );
    let cases = [
        (
            "fn collatz(",
            "print(collatz(27))\n  countdown()",
            "111\n3\n2\n1\nlift\noff\n",
        ),
        (
            "fn first_power_above(",
            "print(first_power_above(1000))",
            "1024\n",
        ),
        (
            "fn describe(n",
            "print(describe(50) + describe(-1))",
            "manyless than nothing\n",
        ),
        (
            "fn make_adder(",
            "print(make_adder(2)(3))\n  print(count_long([\"short\", \"long enough\"]))",
            "5\n1\n",
        ),
        ("fn gcd(", "print(gcd(12, 18))", "6\n"),
        (
            "fn greet(names",
            "greet([\"Ala\", \"Olek\"])",
            "hello Ala, Olek, you are 2 people\n",
        ),
        (
            "fn adults(",
            "print(adults([Person { name: \"Ala\", age: 20 }, Person { name: \"Olek\", age: 7 }]))",
            "[\"Ala\"]\n",
        ),
    ];
    for (code, call, wanted) in cases {
        let source = format!("{}\nfn main() {{\n  {call}\n}}\n", example(code));
        assert_eq!(output(&source), wanted, "{source}");
    }
    let bank = [
        example("struct Account {"),
        example("fn deposit("),
        example("fn withdraw("),
        "fn main() {\n  print(demo())\n  print(demo().pay_twice(40))\n  print(demo().pay_twice(5))\n}\n",
    ];
    let wanted = "Account { owner: \"Weles\", balance: 70 }\n\
                  Err(NotEnough(10))\n\
                  Ok(Account { owner: \"Weles\", balance: 60 })\n";
    assert_eq!(output(&bank.join("\n")), wanted);
}
