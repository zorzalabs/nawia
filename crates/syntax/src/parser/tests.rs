use nawia_diagnostics::{Color, SourceFile, render};
use proptest::prelude::*;

use super::*;
use crate::dump::{Node, dump, item_node};

/// The tree of some statements, without the function around them. There must
/// be no mistakes.
fn tree(code: &str) -> String {
    let source = format!("fn f() {{\n{code}\n}}");
    let parsed = parse(&source);
    assert_eq!(parsed.diagnostics, [], "{code}");
    let function = item_node(&parsed.program.items[0]);
    let block = function.children.last().expect("a function has a body");
    let lines: Vec<String> = (block.children.iter())
        .map(|node| node.on_one_line(1000).expect("a short tree"))
        .collect();
    lines.join("\n")
}

/// The codes of everything that is wrong.
fn codes(source: &str) -> Vec<&'static str> {
    parse(source).diagnostics.iter().map(|d| d.code).collect()
}

/// The codes for some statements in a function.
fn codes_in(code: &str) -> Vec<&'static str> {
    codes(&format!("fn f() {{\n{code}\n}}\n"))
}

#[test]
fn precedence() {
    let cases = [
        ("a + b * c", "(+ a (* b c))"),
        ("a * b + c", "(+ (* a b) c)"),
        ("a - b - c", "(- (- a b) c)"),
        ("a / b * c % d", "(% (* (/ a b) c) d)"),
        (
            "a || b && c == d + e * -f",
            "(|| a (&& b (== c (+ d (* e (- f))))))",
        ),
        (
            "a * b + c < d && e || g",
            "(|| (&& (< (+ (* a b) c) d) e) g)",
        ),
        ("a && b && c || d || e", "(|| (|| (&& (&& a b) c) d) e)"),
        ("-a.b", "(- (. a b))"),
        ("!a(b)", "(! (call a b))"),
        ("--a", "(- (- a))"),
        ("a--b", "(- a (- b))"),
        ("-a * b", "(* (- a) b)"),
        ("(a + b) * c", "(* (paren (+ a b)) c)"),
        ("a.b(c)[d]?.e", "(. (? (index (call (. a b) c) d)) e)"),
        ("a == b && c != d", "(&& (== a b) (!= c d))"),
        ("a < b == (c < d)", ""),
    ];
    for (code, wanted) in cases {
        if wanted.is_empty() {
            assert_eq!(codes_in(code), ["E0108"], "{code}");
        } else {
            assert_eq!(tree(code), wanted, "{code}");
        }
    }
}

#[test]
fn the_smallest_int() {
    assert_eq!(tree("-9223372036854775808"), "-9223372036854775808");
    assert_eq!(tree("-9223372036854775807"), "(- 9223372036854775807)");
    assert_eq!(tree("a - 1"), "(- a 1)");
    for code in [
        "9223372036854775808",
        "a - 9223372036854775808",
        "-9223372036854775808.abs()",
        "-(9223372036854775808)",
    ] {
        assert_eq!(codes_in(code), ["E0007"], "{code}");
    }
    let arms = "match a { -9223372036854775808 => b, -5..=-1 => c }";
    assert_eq!(
        tree(arms),
        "(match a (arm -9223372036854775808 b) (arm -5..=-1 c))"
    );
}

/// Rule 1 of SPEC §2: newlines mean nothing inside `( )` and `[ ]`, but a
/// block inside them brings the normal rules back.
#[test]
fn newlines_in_brackets() {
    assert_eq!(tree("f(a\n, b\n- c\n)"), "(call f a (- b c))");
    assert_eq!(tree("[\na\n,\nb\n]"), "(array a b)");
    assert_eq!(tree("(a\n(b)\n)"), "(paren (call a b))");
    assert_eq!(tree("a[\nb\n]"), "(index a b)");
    assert_eq!(
        tree("f(fn() {\na\n- b\n}\n, c)"),
        "(call f (closure (block (drop a) (- b))) c)"
    );
    assert_eq!(
        tree("(match a { b => c\n-1 => d\n})"),
        "(paren (match a (arm b c) (arm -1 d)))"
    );
}

/// Rule 2: a statement goes on if the line ends where it can't be complete.
#[test]
fn newlines_after_unfinished_code() {
    assert_eq!(tree("a +\nb"), "(+ a b)");
    assert_eq!(tree("a -\nb"), "(- a b)");
    assert_eq!(tree("let a =\nb\nc"), "(let a b)\nc");
    assert_eq!(tree("let a:\nInt =\nb\nc"), "(let a Int b)\nc");
    assert_eq!(tree("a +=\nb\nc"), "(+= a b)\nc");
    assert_eq!(tree("a.\nb"), "(. a b)");
    assert_eq!(tree("!\na"), "(! a)");
    assert_eq!(tree("if a\n{ b }"), "(if a (block b))");
    assert_eq!(
        tree("for i in 0..\n3\n{ b }\nc"),
        "(for i (.. 0 3) (block b))\nc"
    );
    let source = "fn f(a: Int,\nb: Int)\n-> Int\n{\na\n}\nstruct P\n{ x: Int,\n y: Int\n}\n";
    assert_eq!(codes(source), [""; 0]);
}

/// Rule 3: a statement goes on if the next line starts with `.`, `else` or a
/// binary operator other than `-`.
#[test]
fn newlines_before_operators() {
    assert_eq!(tree("a\n.b()\n\n  .c"), "(. (call (. a b)) c)");
    assert_eq!(
        tree("if a { b }\nelse if c { d }\nelse { e }"),
        "(if a (block b) (if c (block d) (block e)))"
    );
    for op in [
        "+", "*", "/", "%", "<", "<=", ">", ">=", "==", "!=", "&&", "||",
    ] {
        assert_eq!(tree(&format!("a\n{op} b")), format!("({op} a b)"));
    }
    assert_eq!(tree("a\n// why\n+ b"), "(+ a b)");
}

/// A line that starts with `-`, `(` or `[` is always a new statement.
#[test]
fn newlines_that_end_a_statement() {
    assert_eq!(tree("a\n- b"), "(drop a)\n(- b)");
    assert_eq!(tree("a\n(b)"), "(drop a)\n(paren b)");
    assert_eq!(tree("a\n[b]"), "(drop a)\n(array b)");
    assert_eq!(tree("let a = b\n(c)"), "(let a b)\n(paren c)");
    assert_eq!(tree("if a { b }\n-c"), "(drop (if a (block b)))\n(- c)");
    assert_eq!(tree("None\n{ a }"), "(drop None)\n(block a)");
}

#[test]
fn return_takes_a_value_only_from_its_line() {
    assert_eq!(tree("return a"), "(return a)");
    assert_eq!(tree("return\na"), "(drop return)\na");
    assert_eq!(tree("if a { return }"), "(if a (block return))");
    assert_eq!(
        tree("if a { return { b } }"),
        "(if a (block (return (block b))))"
    );
    assert_eq!(
        tree("match a { b => return, c => break\nd => continue }"),
        "(match a (arm b return) (arm c break) (arm d continue))"
    );
}

#[test]
fn braces_after_a_name() {
    assert_eq!(
        tree("if a == P { x: 1 } { b }"),
        "(if (== a (struct P (field x 1))) (block b))"
    );
    assert_eq!(tree("if a == None { b }"), "(if (== a None) (block b))");
    assert_eq!(
        tree("if a == None { b = 1 }"),
        "(if (== a None) (block (= b 1) ()))"
    );
    assert_eq!(tree("if a == None { }"), "(if (== a None) {})");
    assert_eq!(tree("if { a } { b }"), "(if (block a) (block b))");
    assert_eq!(
        tree("match P { x: 1, y: 2, } { }"),
        "(match (struct P (field x 1) (field y 2)))"
    );
}

#[test]
fn maps_and_arrays() {
    assert_eq!(tree("[]"), "[]");
    assert_eq!(tree("[:]"), "[:]");
    assert_eq!(tree("[a, b,]"), "(array a b)");
    assert_eq!(tree("[\"a\": 1, b: [:],]"), "(map (: \"a\" 1) (: b [:]))");
    assert_eq!(
        tree("for (k, _) in m.entries() { }"),
        "(for (entry k _) (call (. m entries)) {})\n()"
    );
    assert_eq!(
        tree("m[k] += 1\na.b[c].d = e"),
        "(+= (index m k) 1)\n(= (. (index (. a b) c) d) e)\n()"
    );
}

#[test]
fn strings() {
    assert_eq!(tree(r#""""#), r#""""#);
    assert_eq!(
        tree(r#""a{b + "c{d}"}e""#),
        r#"(string "a" (+ b (string "c" d)) "e")"#
    );
    assert_eq!(
        tree(r#""{if a { b } else { c }}""#),
        "(string (if a (block b) (block c)))"
    );
}

#[test]
fn types() {
    assert_eq!(
        tree("let a: fn(Int, Array<fn()>) -> Map<String, Option<T>>= b"),
        "(let a (fn Int (Array (fn)) (-> (Map String (Option T)))) b)\n()"
    );
    // The longest token wins in the lexer, so here the parser splits `>=`.
    assert_eq!(tree("let a: Array<Int>= []"), "(let a (Array Int) [])\n()");
}

#[test]
fn patterns() {
    assert_eq!(
        tree(
            "match a {
                _ if b > 1 => c,
                J.Null | Some(\"x\", -1) | true => d
                P { x: 1..2, y, .. } => { e }
                P { } => f,
            }"
        ),
        "(match a \
         (arm _ (if (> b 1)) c) \
         (arm (| J.Null (Some \"x\" -1) true) d) \
         (arm (struct P (field x 1..2) y ..) (block e)) \
         (arm (struct P) f))"
    );
}

#[test]
fn closures() {
    assert_eq!(
        tree("fn(a, b: Int) -> Int { a }(c)"),
        "(call (closure a (param b Int) (-> Int) (block a)) c)"
    );
    assert_eq!(tree("let f = fn() { }"), "(let f (closure {}))\n()");
}

/// These words mean nothing special, so a program may use them as names.
#[test]
fn words_that_are_not_keywords() {
    for code in [
        "let null = 1\nnull + null",
        "let not = fn(a) { a }\nnot(a)\nnot (a)",
        "xs.each(fn(null) { null })",
        "match a { nil => nil }",
        "let case = 1\nmatch a { case => 1, b => case }",
        "let function = f\nif function(a) { b }",
        "let mut = 1\nlet const = mut\nconst",
        "and(a)\nor(b)",
        "let elif = f\nif a { b }\nelif(c)",
        "import(a)\ndef(b)",
    ] {
        assert_eq!(codes_in(code), [""; 0], "{code}");
    }
    assert_eq!(
        codes("fn f() { not(null) }\nfn not(a: Int) { }\n"),
        ["E0110"]
    );
    assert_eq!(codes_in("not(a)"), ["E0109"]);
}

/// The places where a block must not end too early.
#[test]
fn strange_indentation_is_fine() {
    let source =
        "fn f() {\n      if a {\n  b()\n }\n  else {\n c() }\n          }\nfn g() {\nd()\n}\n";
    assert_eq!(codes(source), [""; 0]);
}

/// The names of the functions and how many statements each one has.
fn shape(source: &str) -> Vec<(String, usize)> {
    let items = parse(source).program.items.into_iter();
    items
        .map(|item| match item.kind {
            crate::ast::ItemKind::Function(f) => {
                let count = f.body.statements.len() + f.body.value.iter().len();
                (f.name.text, count)
            }
            _ => (String::new(), 0),
        })
        .collect()
}

/// One wrong bracket gives one error, and everything else is read as it was
/// meant.
#[test]
fn one_wrong_bracket() {
    let cases = [
        // A `}` is missing.
        (
            "fn f() {\n  if a {\n    b()\n  c()\n}\nfn g() {\n  d()\n}\n",
            "E0103",
        ),
        (
            "fn f() {\n  if a {\n    b()\n  }\n  c()\n\nfn g() {\n  d()\n}\n",
            "E0103",
        ),
        ("fn f() {\na()\nc()\nfn g() {\nd()\n}\n", "E0103"),
        // A `{` is missing.
        (
            "fn f() {\n  if a\n    b()\n  }\n  c()\n}\nfn g() {\n  d()\n}\n",
            "E0105",
        ),
        (
            "fn f() {\n  if a:\n    b()\n  }\n  c()\n}\nfn g() {\n  d()\n}\n",
            "E0105",
        ),
        ("fn f()\n  b()\n  c()\n}\nfn g() {\n  d()\n}\n", "E0105"),
        // One is too many.
        (
            "fn f() {\n  a()\n  c()\n}\n}\nfn g() {\n  d()\n}\n",
            "E0104",
        ),
        ("fn f() {\n  a(b))\n  c()\n}\nfn g() {\n  d()\n}\n", "E0104"),
        ("fn f() {\n  a(b])\n  c()\n}\nfn g() {\n  d()\n}\n", "E0104"),
        // Others.
        ("fn f() {\n  a(b\n  c()\n}\nfn g() {\n  d()\n}\n", "E0103"),
        ("fn f() {\n  a([b)\n  c()\n}\nfn g() {\n  d()\n}\n", "E0103"),
        (
            "fn f() {\n  a([b))\n  c()\n}\nfn g() {\n  d()\n}\n",
            "E0104",
        ),
        (
            "fn f() {\n  a(h([b))\n  c()\n}\nfn g() {\n  d()\n}\n",
            "E0103",
        ),
        ("fn f() {\n  a(b]\n  c()\n}\nfn g() {\n  d()\n}\n", "E0104"),
        (
            "fn f() {\n  if (a {\n  }\n  c()\n}\nfn g() {\n  d()\n}\n",
            "E0103",
        ),
        (
            "fn f() {\n  a(fn() {\n    b()\n  )\n  c()\n}\nfn g() {\n  d()\n}\n",
            "E0103",
        ),
    ];
    for (source, code) in cases {
        assert_eq!(codes(source), [code], "{source}");
        let wanted = [("f".to_string(), 2), ("g".to_string(), 1)];
        assert_eq!(shape(source), wanted, "{source}");
    }
    // Here the function ends too early, and `c()` is not to blame for that.
    let source = "fn f() {\n  if a {\n    b()\n  }}\n  c()\n}\n";
    assert_eq!(codes(source), ["E0104"]);
}

/// Every mistake is reported, and none of them twice.
#[test]
fn one_mistake_gives_one_error() {
    let cases: &[(&str, &[&str])] = &[
        ("let x =", &["E0101"]),
        ("let x = \nlet y = 1", &["E0101"]),
        ("let x = )", &["E0104"]),
        ("let x = (", &["E0103"]),
        ("f(1, , 2)", &["E0101"]),
        ("f(a +, b *, c)", &["E0101", "E0101"]),
        ("f(a b, c d)", &["E0106", "E0106"]),
        ("a b c d e", &["E0102"]),
        ("a b\nc d", &["E0102", "E0102"]),
        ("whlie x < 3 {\n  a b\n}", &["E0128", "E0102"]),
        ("try { a b } catch (e) { c d }", &["E0111", "E0102"]),
        ("new A(b c)", &["E0111", "E0106"]),
        ("match a { B(..) => 1, C(d, ..) => 2 }", &["E0123", "E0123"]),
        ("while x y { a b }", &["E0101", "E0102"]),
        ("if { a b }", &["E0101", "E0102"]),
        ("if x = 1 { a b }", &["E0107", "E0102"]),
        ("for (i = 0; i < 9; i++) { a b }", &["E0126", "E0102"]),
        ("for x on xs { a b }", &["E0128", "E0102"]),
        (
            "match a { 1 -> b, 2 : c, d e => g, h => i + }",
            &["E0101", "E0101", "E0101", "E0101"],
        ),
        ("match a { 1.5..2.5 => b, (c) => d }", &["E0123", "E0123"]),
        ("match a ? b : c { d => e + }", &["E0120", "E0101"]),
        (
            "let a: = 1\nlet b: Array<> = 1\nlet c: Map<A B> = 1",
            &["E0101", "E0101", "E0101"],
        ),
        (
            "\"{a b} {} {c:>5} {d @}\"",
            &["E0101", "E0117", "E0101", "E0008"],
        ),
        ("a < b < c < d", &["E0108"]),
        ("a and b and c or d", &["E0109", "E0109"]),
        ("x = null\ny = null", &["E0110"]),
        ("i++\nj++\nk--", &["E0112", "E0112"]),
        (
            "let f = x => y => x\nlet g = (a, b) => a b",
            &["E0115", "E0102"],
        ),
        ("@\n@", &["E0008"]),
        ("import a\nb()", &["E0111"]),
        ("import a", &["E0111"]),
        ("switch x { a b }", &["E0111", "E0101"]),
        ("fn g(a, b) { c d }", &["E0119", "E0113", "E0102"]),
        ("let x = a.b.\nlet y = 2", &["E0101"]),
        ("P { x: 1, y 2, z }", &["E0101", "E0124"]),
        ("[1: 2, 3, 4: 5]\n[1, 2: 3]", &["E0101", "E0101"]),
        ("else { a b }", &["E0101"]),
        ("a(b: 1, c: 2)\nd(e: 3)", &["E0101"]),
    ];
    for (code, wanted) in cases {
        assert_eq!(codes_in(code), *wanted, "{code}");
    }
    let cases: &[(&str, &[&str])] = &[
        ("fn", &["E0101"]),
        ("fn f", &["E0101"]),
        ("fn f(", &["E0103"]),
        ("fn f(a", &["E0103", "E0113"]),
        ("fn f()", &["E0105"]),
        ("fn f() {", &["E0103"]),
        ("struct", &["E0101"]),
        ("struct P", &["E0101"]),
        ("struct P { x: }", &["E0101"]),
        ("struct P { x Int, y: Int z: Int }", &["E0101", "E0106"]),
        ("enum E { A(, B }", &["E0103"]),
        ("let x", &["E0101"]),
        ("a()\nb()\n", &["E0119"]),
        ("}\n}\n", &["E0104"]),
        ("hello", &["E0119"]),
        (",\n,", &["E0101", "E0101"]),
        ("import a\nimport b\n", &["E0111"]),
        ("pub fn f() { }\npub struct P { x: Int }\n", &["E0111"]),
        ("fnc main() { a() }", &["E0128"]),
        ("String f(int a) { a b }", &["E0111", "E0113", "E0102"]),
        (
            "public static void main() { }",
            &["E0111", "E0111", "E0111"],
        ),
    ];
    for (source, wanted) in cases {
        assert_eq!(codes(source), *wanted, "{source}");
    }
}

/// The source after the first fix of every error.
fn fixed(source: &str) -> String {
    let diagnostics = parse(source).diagnostics.into_iter();
    let mut edits: Vec<_> = diagnostics
        .flat_map(|d| d.help.into_iter().next())
        .flat_map(|help| help.edits)
        .collect();
    edits.sort_by_key(|e| std::cmp::Reverse((e.span.start, e.span.end)));
    let mut text = source.to_string();
    for edit in edits {
        text.replace_range(edit.span.start..edit.span.end, &edit.replacement);
    }
    text
}

#[test]
fn fixes_really_fix() {
    let cases = [
        ("a b", "a(b)"),
        ("let a = 1 let b = 2", "let a = 1\nlet b = 2"),
        ("f([a)", "f([a])"),
        ("f(a]", "f(a)"),
        ("f(a))", "f(a)"),
        ("if a b()", "if a { b() }"),
        ("if a: b()", "if a { b() }"),
        ("  if a\n    b()", "  if a {\n    b()\n  }"),
        (
            "  if a:\n    b()\n    c()\n  d()",
            "  if a {\n    b()\n    c()\n  }\n  d()",
        ),
        ("f(a b)", "f(a, b)"),
        ("if a = b { }", "if a == b { }"),
        ("a < b <= c < d", "a < b && b <= c && c < d"),
        ("a and not b or c", "a && !b || c"),
        ("not a == b", "!(a == b)"),
        ("not (a)", "!(a)"),
        ("let x = null", "let x = None"),
        ("const a = 1\nlet mut b = 2", "let a = 1\nvar b = 2"),
        ("a === b\na !== b\na <> b", "a == b\na != b\na != b"),
        ("if a { } elif b { }", "if a { } else if b { }"),
        ("a.b++", "a.b += 1"),
        ("++a\nb.c--", "a += 1\nb.c -= 1"),
        ("f(x => x + 1)", "f(fn(x) { x + 1 })"),
        ("f((x, y) => { x })", "f(fn(x, y) { x })"),
        ("f(() => 1)", "f(fn() { 1 })"),
        ("f(|x: Int, y| x)", "f(fn(x: Int, y) { x })"),
        ("f(|| 1)", "f(fn() { 1 })"),
        ("f(function(x) { x })", "f(fn(x) { x })"),
        ("f(fn(x) => x)", "f(fn(x) { x })"),
        ("f(fn x { x })", "f(fn(x) { x })"),
        ("\"{}\"", r#""\{\}""#),
        ("_ = a", "let _ = a"),
        ("P { x, y: 1 }", "P { x: x, y: 1 }"),
        ("P { x = 1 }", "P { x : 1 }"),
        ("for (a in b) { }", "for a in b { }"),
        ("for a on b { }", "for a in b { }"),
        ("for a b { }", "for a in b { }"),
        ("whle a { }", "while a { }"),
        ("if a { } esle { }", "if a { } else { }"),
        ("let a = mtach b { _ => 1 }", "let a = match b { _ => 1 }"),
        ("retrun 1", "return 1"),
        ("let a = f\"b {c}\"", "let a = \"b {c}\""),
        ("let a = new B { c: 1 }", "let a = B { c: 1 }"),
        ("switch (a) { _ => 1 }", "match (a) { _ => 1 }"),
        ("for a, b in c { }", "for (a, b) in c { }"),
        ("for a of b { }", "for a in b { }"),
        (
            "match a { 1 -> b, 2: c, else => d }",
            "match a { 1 => b, 2 => c, _ => d }",
        ),
        ("match a { b => c += 1 }", "match a { b => { c += 1 } }"),
        (
            "match a { 1 || 2 => b, case 3 => c }",
            "match a { 1 | 2 => b, 3 => c }",
        ),
        (
            "match a { A() => b, P { x, .., } => c }",
            "match a { A => b, P { x, .. } => c }",
        ),
        ("let a: string = b", "let a: String = b"),
        ("let a: i32[]? = b", ""),
        ("let a: [Int] = b", "let a: Array<Int> = b"),
        ("let a: () = b", "let a: Unit = b"),
        ("x: Int = 5", "let x: Int = 5"),
        ("f(a: 1)", "f(1)"),
        ("+1", "1"),
    ];
    for (code, wanted) in cases {
        if wanted.is_empty() {
            continue;
        }
        let around = |code: &str| format!("fn f() {{\n{code}\n}}\n");
        assert!(!codes_in(code).is_empty(), "{code}");
        assert_eq!(fixed(&around(code)), around(wanted));
        assert_eq!(codes_in(wanted), [""; 0], "{wanted}");
    }
    let cases = [
        ("fn f() {\n  a() // b\n", "fn f() {\n  a() // b\n}\n"),
        ("fn f() { a()", "fn f() { a() }"),
        ("fn f(Int a, string b) { }", "fn f(a: Int, b: String) { }"),
        ("fn f(): Int { 1 }", "fn f() -> Int { 1 }"),
        ("fn f() Int { 1 }", "fn f() -> Int { 1 }"),
        ("fn f { }", "fn f() { }"),
        ("fn f() = 1", "fn f() { 1 }"),
        (
            "def f():\n  a\n  b\nlet c = 1",
            "fn f() {\n  a\n  b\n}\nlet c = 1",
        ),
        ("pub fn f() { }", "fn f() { }"),
        ("class A { x: Int }", "struct A { x: Int }"),
        (
            "struct my_point {\n  x: Int\n  Y: Int\n}",
            "struct MyPoint {\n  x: Int,\n  y: Int\n}",
        ),
        ("struct P { var x: Int }", "struct P { x: Int }"),
        ("enum E { a, B(c: Int), D() }", "enum E { A, B(Int), D }"),
        ("var a = 1\nlet MAX_SIZE = 2", "let a = 1\nlet max_size = 2"),
    ];
    for (source, wanted) in cases {
        assert!(!codes(source).is_empty(), "{source}");
        assert_eq!(fixed(source), wanted);
        assert_eq!(codes(wanted), [""; 0], "{wanted}");
    }
}

/// Declarations in the wrong place are kept, so that uses of them are fine.
#[test]
fn misplaced_declarations_are_kept() {
    let source = "fn f() {\n  fn g() { }\n  struct P { x: Int, fn h() { } }\n}\n";
    let parsed = parse(source);
    let codes: Vec<_> = parsed.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["E0119", "E0119"]);
    assert_eq!(parsed.program.items.len(), 4);
}

fn nawia_blocks(text: &str) -> impl Iterator<Item = &str> {
    (text.split("```nawia\n").skip(1)).map(|block| block.split("```").next().unwrap_or(""))
}

#[test]
fn spec_examples() {
    let mut count = 0;
    for code in nawia_blocks(include_str!("../../../../docs/SPEC.md")) {
        assert_eq!(parse(code).diagnostics, [], "{code}");
        count += 1;
    }
    assert!(count > 10);
}

/// Every code has an entry whose first example gives that error, and whose
/// second example gives none.
#[test]
fn error_docs() {
    let docs = include_str!("../../../../docs/ERRORS.md");
    for code in PARSER_CODES {
        let (_, entry) = docs
            .split_once(&format!("### {code}: "))
            .unwrap_or_else(|| panic!("{code} is missing in docs/ERRORS.md"));
        let entry = entry.split("\n### ").next().unwrap_or("");
        let mut examples = nawia_blocks(entry);
        let wrong = codes(examples.next().expect(code));
        assert!(
            !wrong.is_empty() && wrong.iter().all(|c| c == code),
            "{code}: {wrong:?}"
        );
        assert_eq!(codes(examples.next().expect(code)), [""; 0], "{code}");
    }
}

/// Runs something with little stack. A browser gives 1 MB, but a build for tests
/// needs more than twice as much as a release.
fn with_small_stack(test: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new()
        .stack_size(match cfg!(debug_assertions) {
            true => 2 << 20,
            false => 1 << 20,
        })
        .spawn(test);
    thread.expect("a thread").join().expect("no stack overflow");
}

#[test]
fn deep_nesting_gives_an_error() {
    let pieces = [
        ("(", "a", ")"),
        ("[", "a", "]"),
        ("{", "a", "}"),
        ("f(", "a", ")"),
        ("-", "a", ""),
        ("not ", "a", ""),
        ("", "a", " + b"),
        ("", "a", " < b"),
        ("", "a", ".b"),
        ("", "a", "()"),
        ("", "a", "[0]"),
        ("", "a", "?"),
        ("a + (", "b", ")"),
        ("if a { b } else ", "{ c }", ""),
        ("if a { ", "b", " }"),
        ("if ", "a", " { b }"),
        ("while a { ", "b", " }"),
        ("while a ", "b", ""),
        ("match a { b => ", "c", " }"),
        ("match a { b if ", "c", " => d }"),
        ("fn() { ", "a", " }"),
        ("fn f() { ", "a", " }"),
        ("x => ", "a", ""),
        ("|x| ", "a", ""),
        ("return ", "a", ""),
        ("\"{", "a", "}\""),
        ("let a: Array<", "Int", "> = b"),
        ("let a: fn() -> ", "Int", " = b"),
        ("let a: ", "Int", "[] = b"),
        ("match a { Some(", "b", ") => c }"),
        ("a ? ", "b", " : c"),
        ("a = ", "b", ""),
        ("let a = ", "b", ""),
        ("P { x: ", "1", " }"),
        ("@", "a", ""),
        ("", "a", " @"),
        ("++", "a", ""),
        ("a ** ", "b", ""),
        ("a ?? ", "b", ""),
        ("((", "a", ")"),
        ("[(", "a", "]"),
        ("a(b, ", "c", "))"),
    ];
    with_small_stack(move || {
        for (before, middle, after) in pieces {
            for times in [50, 99, 100, 150, 250, 5_000] {
                let code = [&before.repeat(times), middle, &after.repeat(times)].concat();
                let source = format!("fn f() {{\n{code}\n}}\nfn g() {{ a b }}\n");
                let parsed = parse(&source);
                // Other stages walk through the tree as well.
                dump(&parsed.program);
                let found: Vec<_> = parsed.diagnostics.iter().map(|d| d.code).collect();
                let deep = found.iter().filter(|&&code| code == "E0121").count();
                assert!(deep <= 1, "{before}{middle}{after}");
                assert!(found.contains(&"E0102"), "{before}{middle}{after}");
            }
        }
        let deep = format!("fn f() {{ {}a{} }}", "(".repeat(5_000), ")".repeat(5_000));
        assert_eq!(codes(&deep), ["E0121"]);
        let sum = format!("fn f() {{ a{} }}", " + a".repeat(5_000));
        assert_eq!(codes(&sum), ["E0121"]);
        let fine = format!("fn f() {{ {}a{} }}", "(".repeat(80), ")".repeat(80));
        assert_eq!(codes(&fine), [""; 0]);
        let fine = format!("fn f() {{ a{} }}", " + a".repeat(180));
        assert_eq!(codes(&fine), [""; 0]);
    });
}

/// A slow algorithm would need minutes for these.
#[test]
fn long_inputs_are_fast() {
    let start = std::time::Instant::now();
    for piece in [
        "(",
        ")",
        "{",
        "}",
        "[",
        "]",
        "(]",
        "{)",
        "(}",
        "a ",
        "a\n",
        "a b\n",
        "a, ",
        "a;",
        "a = ",
        "if a ",
        "if a:\n",
        "fn f(",
        "fn f() {",
        "fn f()\n",
        "fn ",
        "\"{a",
        "\"{}\"",
        "a < ",
        "a and ",
        "null ",
        "x => ",
        "(a, ",
        "|",
        "1..",
        "@",
        "@ a",
        "match a {",
        "let ",
        "let a ",
        "struct A {",
        "struct ",
        "enum E { A ",
        "for ",
        "for (",
        "? ",
        "a ? b : ",
        "a++\n",
        "++",
        ". ",
        "import a\n",
        "pub ",
        "pub fn ",
        "const a = 1\n",
        ": ",
        "=> ",
        "else ",
        "elif a ",
        "{ a: ",
        "P { a, ",
        "[a: ",
        "function(",
        "if a { b }\n} ",
        "Array<",
        ">= ",
    ] {
        for around in ["", "fn f() {\n"] {
            let now = std::time::Instant::now();
            parse(&format!("{around}{}", piece.repeat(20_000)));
            let time = now.elapsed().as_secs();
            assert!(time < 10, "{piece:?} took {time} seconds");
        }
    }
    let seconds = start.elapsed().as_secs();
    assert!(seconds < 120, "took {seconds} seconds");
}

/// Checks that each node lies inside the one around it.
fn check_spans(node: &Node, source: &str) {
    assert!(node.span.start <= node.span.end && node.span.end <= source.len());
    assert!(source.is_char_boundary(node.span.start) && source.is_char_boundary(node.span.end));
    for child in &node.children {
        assert!(
            node.span.start <= child.span.start && child.span.end <= node.span.end,
            "{} {:?} is not inside {} {:?} in {source:?}",
            child.label,
            child.span,
            node.label,
            node.span,
        );
        check_spans(child, source);
    }
}

/// Checks what must hold for every input at all.
fn check_invariants(source: &str) {
    let parsed = parse(source);
    for item in &parsed.program.items {
        check_spans(&item_node(item), source);
    }
    let file = SourceFile::new("a.nwa", source);
    for diagnostic in parsed.diagnostics {
        render(&file, &diagnostic, Color::On);
        for mut help in diagnostic.help {
            help.edits.sort_by_key(|e| (e.span.start, e.span.end));
            for pair in help.edits.windows(2) {
                assert!(pair[0].span.end <= pair[1].span.start, "{source:?}");
            }
        }
    }
}

#[test]
fn spans_of_correct_programs() {
    for code in nawia_blocks(include_str!("../../../../docs/SPEC.md")) {
        check_invariants(code);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    /// Random tokens. They hardly ever make sense, but must never cause a
    /// crash or an endless loop.
    #[test]
    fn any_tokens(
        pieces in prop::collection::vec(
            prop::sample::select(vec![
                "break", "continue", "else", "enum", "false", "fn", "fn f(", "for", "if", "in",
                "let", "match", "return", "struct", "true", "var", "while", "(", ")", "[", "]",
                "{", "}", "(", ")", "[", "]", "{", "}", ",", ":", ".", "..", "..=", "?", "->",
                "=>", "|", "+", "-", "*", "/", "%", "!", "&&", "||", "==", "!=", "<", "<=", ">",
                ">=", "=", "+=", "++", "--", "**", "??", "===", "a", "b", "x", "A", "B", "_", "1",
                "2.5", "9223372036854775808", "\"", "\"s\"", "\"{", "}\"", "\n", "\n", "\n", "\n  ",
                "\n    ", ";", "@", "#", "1x", "and", "or", "not", "null", "const", "mut",
                "function", "def", "class", "pub", "import", "elif", "case", "of", "then", "P {",
                "fn main() {\n", "struct P { x: Int }\n", "żó", "’", "– ", "/*",
            ]),
            0..40,
        ),
        spaces in prop::collection::vec(prop::bool::ANY, 40),
    ) {
        let mut source = String::new();
        for (piece, space) in pieces.iter().zip(spaces) {
            source.push_str(piece);
            if space {
                source.push(' ');
            }
        }
        check_invariants(&source);
        check_invariants(&format!("fn main() {{\n{source}\n}}\n"));
        parse_input(&source);
    }

    /// Correct programs with one piece missing, doubled or replaced.
    #[test]
    fn damaged_programs(which in 0usize..14, at in 0usize..2000, length in 0usize..12, add in "[(){}\\[\\],.:=\n a]{0,2}") {
        let spec = include_str!("../../../../docs/SPEC.md");
        let blocks: Vec<&str> = nawia_blocks(spec).collect();
        let mut source = blocks[which % blocks.len()].to_string();
        let start = source.floor_char_boundary(at % source.len());
        let end = source.floor_char_boundary((start + length).min(source.len()));
        source.replace_range(start..end.max(start), &add);
        check_invariants(&source);
    }
}

/// In an interactive session, code needs no function around it.
#[test]
fn inputs() {
    let parsed = parse_input("fn f() -> Int { 1 }\nlet a = f()\nstruct P { x: Int }\na + 1\n");
    assert_eq!(parsed.diagnostics, []);
    assert_eq!(parsed.program.items.len(), 2);
    assert_eq!(parsed.code.statements.len(), 1);
    assert!(parsed.code.value.is_some());

    let empty = parse_input("  // only a comment");
    assert_eq!((empty.diagnostics.len(), empty.code.value), (0, None));
    for broken in [
        ")", "let", "fn f( {", "a b c", "= 1", "}", "\"{", "import x",
    ] {
        assert!(!parse_input(broken).diagnostics.is_empty(), "{broken}");
    }
}
