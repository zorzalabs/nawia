use nawia_diagnostics::{Color, SourceFile, render};
use proptest::prelude::*;

use super::*;
use TokenKind::*;

/// The tokens without the final `Eof`. The source must have no mistakes.
fn tokens(source: &str) -> Vec<TokenKind> {
    let lexed = lex(source);
    assert_eq!(lexed.diagnostics, [], "{source}");
    kinds(lexed)
}

fn kinds(lexed: Lexed) -> Vec<TokenKind> {
    let mut kinds: Vec<_> = lexed.tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(kinds.pop(), Some(Eof));
    kinds
}

/// The tokens and error codes of a source with mistakes.
fn broken(source: &str) -> (Vec<TokenKind>, Vec<&'static str>) {
    let lexed = lex(source);
    let codes = lexed.diagnostics.iter().map(|d| d.code).collect();
    (kinds(lexed), codes)
}

fn text(text: &str) -> TokenKind {
    Text(text.to_string())
}

#[test]
fn symbols() {
    let all = [
        ("(", LeftParen),
        (")", RightParen),
        ("[", LeftBracket),
        ("]", RightBracket),
        ("{", LeftBrace),
        ("}", RightBrace),
        (",", Comma),
        (":", Colon),
        (".", Dot),
        ("..", DotDot),
        ("..=", DotDotEqual),
        ("?", Question),
        ("->", Arrow),
        ("=>", FatArrow),
        ("|", Pipe),
        ("+", Plus),
        ("-", Minus),
        ("*", Star),
        ("/", Slash),
        ("%", Percent),
        ("!", Bang),
        ("&&", AndAnd),
        ("||", OrOr),
        ("==", EqualEqual),
        ("!=", BangEqual),
        ("<", Less),
        ("<=", LessEqual),
        (">", Greater),
        (">=", GreaterEqual),
        ("=", Equal),
        ("+=", PlusEqual),
        ("-=", MinusEqual),
        ("*=", StarEqual),
        ("/=", SlashEqual),
        ("%=", PercentEqual),
    ];
    for (source, kind) in &all {
        assert_eq!(tokens(source), std::slice::from_ref(kind), "{source}");
    }
    let (sources, kinds): (Vec<_>, Vec<_>) = all.into_iter().unzip();
    assert_eq!(tokens(&sources.join(" ")), kinds);
}

#[test]
fn the_longest_symbol_wins() {
    assert_eq!(tokens("a<=b"), [Lower, LessEqual, Lower]);
    assert_eq!(tokens("==="), [EqualEqual, Equal]);
    assert_eq!(tokens("a-->b"), [Lower, Minus, Arrow, Lower]);
    assert_eq!(tokens("..=.."), [DotDotEqual, DotDot]);
}

#[test]
fn keywords() {
    assert_eq!(
        tokens(
            "break continue else enum false fn for if in let match return struct true var while"
        ),
        [
            Break, Continue, Else, Enum, False, Fn, For, If, In, Let, Match, Return, Struct, True,
            Var, While
        ]
    );
    assert_eq!(tokens("iffy If _if"), [Lower, Upper, Lower]);
}

#[test]
fn names() {
    assert_eq!(tokens("a snake_case x1 _private _1"), vec![Lower; 5]);
    assert_eq!(tokens("A Point HTTP2 Snake_Case"), vec![Upper; 4]);
    assert_eq!(tokens("_ __ _A"), [Underscore, Lower, Lower]);
}

#[test]
fn whole_numbers() {
    assert_eq!(
        tokens("0 42 1_000_000 007 0xff 0xFF 0xdead_beef 0b1010"),
        [0, 42, 1_000_000, 7, 255, 255, 0xdead_beef, 10].map(Int)
    );
    // The smallest Int is written as a minus and this number.
    assert_eq!(tokens("9223372036854775808"), [Int(1 << 63)]);
    assert_eq!(tokens("0x8000_0000_0000_0000"), [Int(1 << 63)]);
}

#[test]
fn decimal_numbers() {
    assert_eq!(
        tokens("3.25 1.0 2.5e-3 1e9 1E+2 1_0.2_5 0.1 1e-400"),
        [3.25, 1.0, 2.5e-3, 1e9, 1e2, 10.25, 0.1, 0.0].map(Float)
    );
}

#[test]
fn a_point_belongs_to_a_number_only_before_a_digit() {
    assert_eq!(tokens("0..10"), [Int(0), DotDot, Int(10)]);
    assert_eq!(tokens("0..=10"), [Int(0), DotDotEqual, Int(10)]);
    assert_eq!(tokens("1.5..2.5"), [Float(1.5), DotDot, Float(2.5)]);
    assert_eq!(tokens("1.to_float"), [Int(1), Dot, Lower]);
    assert_eq!(tokens("1.5.floor"), [Float(1.5), Dot, Lower]);
    assert_eq!(tokens("0xff.abs"), [Int(255), Dot, Lower]);
    assert_eq!(tokens("x.5"), [Lower, Dot, Int(5)]);
}

#[test]
fn strings() {
    assert_eq!(tokens(r#""""#), [StringStart, StringEnd]);
    assert_eq!(
        tokens(r#""żółw 💀""#),
        [StringStart, text("żółw 💀"), StringEnd]
    );
    assert_eq!(
        tokens(r#""\n\t\r\"\\\{\}\0\u{1F480}\u{41}""#),
        [StringStart, text("\n\t\r\"\\{}\0💀A"), StringEnd]
    );
    assert_eq!(
        tokens(r#""a } b""#),
        [StringStart, text("a } b"), StringEnd]
    );
    assert_eq!(
        tokens(r#""// '“”""#),
        [StringStart, text("// '“”"), StringEnd]
    );
}

#[test]
fn interpolation() {
    assert_eq!(
        tokens(r#""a {x} b{1}""#),
        [
            StringStart,
            text("a "),
            InterpolationStart,
            Lower,
            InterpolationEnd,
            text(" b"),
            InterpolationStart,
            Int(1),
            InterpolationEnd,
            StringEnd
        ]
    );
}

#[test]
fn strings_inside_interpolation() {
    assert_eq!(
        tokens(r#""{names.join(", ")}""#),
        [
            StringStart,
            InterpolationStart,
            Lower,
            Dot,
            Lower,
            LeftParen,
            StringStart,
            text(", "),
            StringEnd,
            RightParen,
            InterpolationEnd,
            StringEnd
        ]
    );
    assert_eq!(
        tokens(r#""{"{"x"}"}""#),
        [
            StringStart,
            InterpolationStart,
            StringStart,
            InterpolationStart,
            StringStart,
            text("x"),
            StringEnd,
            InterpolationEnd,
            StringEnd,
            InterpolationEnd,
            StringEnd
        ]
    );
}

#[test]
fn blocks_inside_interpolation() {
    assert_eq!(
        tokens(r#""{if a { b }}" }"#),
        [
            StringStart,
            InterpolationStart,
            If,
            Lower,
            LeftBrace,
            Lower,
            RightBrace,
            InterpolationEnd,
            StringEnd,
            RightBrace
        ]
    );
}

#[test]
fn comments() {
    let source = "a // one\r\n/// two\n//// three\n//";
    let lexed = lex(source);
    let comments: Vec<_> = lexed
        .comments
        .iter()
        .map(|c| (c.kind, &source[c.span.start..c.span.end]))
        .collect();
    assert_eq!(
        comments,
        [
            (CommentKind::Line, "// one"),
            (CommentKind::Doc, "/// two"),
            (CommentKind::Line, "//// three"),
            (CommentKind::Line, "//"),
        ]
    );
    assert_eq!(kinds(lexed), [Lower]);
}

#[test]
fn newlines_are_noted() {
    let lexed = lex("a b\nc // d\r\n\n  \"{e}\" f\n");
    let after_newline: Vec<_> = lexed
        .tokens
        .iter()
        .filter(|t| t.newline_before)
        .map(|t| t.span.start)
        .collect();
    assert_eq!(after_newline, [4, 15, 23]);
}

#[test]
fn byte_order_mark_is_skipped() {
    assert_eq!(tokens("\u{feff}let"), [Let]);
}

// The tests below check that a repaired mistake leaves tokens that the parser
// will be happy with.

#[test]
fn missing_quote_does_not_swallow_the_bracket() {
    let wanted = tokens(r#"print("hello") x"#);
    assert_eq!(broken("print(\"hello)\nx"), (wanted, vec!["E0001"]));

    let (_, codes) = broken("print(\"hello);\nx");
    assert_eq!(codes, ["E0001", "E0011"]);
    assert_eq!(fixed("print(\"hello);\n"), "print(\"hello\")\n");

    let wanted = tokens(r#"f(["a (b)"]) x"#);
    assert_eq!(broken("f([\"a (b)])\nx"), (wanted, vec!["E0001"]));

    // Here the bracket is part of the text.
    let wanted = tokens(r#"let x = "a)" x"#);
    assert_eq!(broken("let x = \"a)\nx"), (wanted, vec!["E0001"]));
}

#[test]
fn missing_quote_does_not_swallow_the_block() {
    let wanted = tokens(r#"if a == "b" { c }"#);
    assert_eq!(broken("if a == \"b {\n c\n}"), (wanted, vec!["E0001"]));
}

#[test]
fn missing_brace_does_not_swallow_the_rest() {
    let wanted = tokens(r#"print("hi {name}") x"#);
    assert_eq!(broken("print(\"hi {name\")\nx"), (wanted, vec!["E0003"]));

    let wanted = tokens(r#"print("{if a { b }}") x"#);
    assert_eq!(broken("print(\"{if a { b\")\nx"), (wanted, vec!["E0003"]));
}

#[test]
fn everything_open_is_closed_at_the_end_of_the_line() {
    let wanted = tokens(r#""{if a { b }}" x"#);
    assert_eq!(broken("\"{if a { b\nx"), (wanted, vec!["E0003"]));
}

#[test]
fn problems_in_code_that_is_read_again_count_once() {
    let (_, codes) = broken("print(\"{a\" @ 1x)\n");
    assert_eq!(codes, ["E0003", "E0008", "E0006"]);

    let lexed = lex("if a == \"b {\u{a0}\n}");
    let codes: Vec<_> = lexed.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["E0001", "E0009"]);
    assert_eq!(lexed.diagnostics[1].help[0].edits.len(), 1);
}

#[test]
fn comments_that_are_read_again_count_once() {
    check_invariants("\"{a\"{b /* c */}\n");
    assert_eq!(lex("\"{a\"{b /* c */}\n").comments.len(), 1);
}

#[test]
fn lookalikes_are_read_as_what_they_look_like() {
    let wanted = tokens("a - b <= { c }");
    let (found, codes) = broken("a − b\u{a0}≤ ｛ c ｝");
    assert_eq!(found, wanted);
    assert_eq!(codes, ["E0009"; 5]);
}

#[test]
fn foreign_quotes_are_read_as_strings() {
    let wanted = tokens(r#"f("a{b}c")"#);
    for source in ["f('a{b}c')", "f(“a{b}c”)", "f(„a{b}c”)", "f(“a{b}c\")"] {
        assert_eq!(broken(source), (wanted.clone(), vec!["E0002"]), "{source}");
    }
}

#[test]
fn semicolons_act_like_newlines() {
    let lexed = lex("a; b");
    assert!(lexed.tokens[1].newline_before);
}

#[test]
fn foreign_comments_are_skipped() {
    assert_eq!(broken("a # b c\nd"), (vec![Lower; 2], vec!["E0013"]));
    assert_eq!(broken("a /* b\n c */ d"), (vec![Lower; 2], vec!["E0012"]));
    // Without an end, only one line is skipped.
    assert_eq!(broken("a /* b\n c"), (vec![Lower; 2], vec!["E0012"]));
    assert!(lex("a /*\n*/ b").tokens[1].newline_before);
}

#[test]
fn a_habit_gives_one_error_with_one_fix_for_all() {
    let source = "let a = 1;\nlet b = 2; let c = żó;\nlet d = żó;\n";
    let lexed = lex(source);
    let codes: Vec<_> = lexed.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["E0011", "E0010"]);
    // Every place is marked, so that an editor can underline all of them.
    let marked: Vec<Vec<_>> = (lexed.diagnostics.iter())
        .map(|d| std::iter::once(&d.main).chain(&d.others))
        .map(|labels| labels.map(|l| (l.span.start, l.text.as_str())).collect())
        .collect();
    let places = |text| source.match_indices(text).map(|(at, _)| at);
    let semicolons: Vec<_> = places(";").map(|at| (at, "not needed")).collect();
    let names: Vec<_> = places("żó")
        .map(|at| (at, "`żó` can't be in a name"))
        .collect();
    assert_eq!(marked, [semicolons, names]);
    assert_eq!(
        fixed(source),
        "let a = 1\nlet b = 2\nlet c = zo\nlet d = zo\n"
    );
}

/// The source after all suggested edits.
fn fixed(source: &str) -> String {
    let mut edits: Vec<Edit> = lex(source)
        .diagnostics
        .into_iter()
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
        ("print(\"a)", "print(\"a\")"),
        ("print(\"a”)", "print(\"a\")"),
        ("if a == \"b {\n}", "if a == \"b\" {\n}"),
        ("'say \"hi\" {x}'", r#""say \"hi\" {x}""#),
        ("“a” + “b”", r#""a" + "b""#),
        ("\"a {b\"", "\"a {b}\""),
        ("\"{\"", "\"\\{\""),
        (r#""C:\dir""#, r#""C:\\dir""#),
        (r#""it\'s""#, r#""it's""#),
        (r#""\x41\u0042\u{43""#, r#""\u{41}\u{0042}\u{43}""#),
        ("1. + .5", "1.0 + 0.5"),
        ("1__0_", "10"),
        ("0XFF 0o17", "0xFF 15"),
        ("a & b", "a && b"),
        ("f(&b)", "f(b)"),
        ("a — b → c", "a - b -> c"),
        ("zażółć = 1", "zazolc = 1"),
        ("# a", "// a"),
        ("/* a */", "// a"),
        (
            "  /*\n   * a\n   b\n   */\n",
            "  //\n   // a\n   // b\n   //\n",
        ),
        ("/* a\n\n b */\n", "// a\n\n // b\n"),
    ];
    for (source, wanted) in cases {
        assert!(!lex(source).diagnostics.is_empty(), "{source}");
        assert_eq!(fixed(source), wanted);
        assert_eq!(lex(wanted).diagnostics, [], "{wanted}");
    }
}

#[test]
fn one_mistake_gives_one_error() {
    assert_eq!(broken("let p = \"C:\\\nx").1, ["E0001"]);
    // Five digits could be one character, or one and a digit. No guessing.
    let lexed = lex(r#""\u1F480""#);
    assert_eq!(lexed.diagnostics.len(), 1);
    let help = &lexed.diagnostics[0].help;
    assert!(help.iter().all(|help| help.edits.is_empty()), "{help:?}");
}

/// Every code block in the spec is free of lexer errors.
#[test]
fn spec_examples() {
    let spec = include_str!("../../../../docs/SPEC.md");
    let blocks: Vec<_> = spec.split("```nawia\n").skip(1).collect();
    assert!(blocks.len() > 10);
    for block in blocks {
        let code = block.split("```").next().unwrap();
        assert_eq!(lex(code).diagnostics, [], "{code}");
    }
}

/// Every code has an entry whose first example gives that error, and whose
/// second example gives none.
#[test]
fn error_docs() {
    let docs = include_str!("../../../../docs/ERRORS.md");
    for code in LEXER_CODES {
        let (_, entry) = docs
            .split_once(&format!("### {code}: "))
            .unwrap_or_else(|| panic!("{code} is missing in docs/ERRORS.md"));
        let entry = entry.split("\n### ").next().unwrap();
        let mut examples = entry
            .split("```nawia\n")
            .skip(1)
            .map(|block| block.split("```").next().unwrap());
        let wrong = lex(examples.next().expect(code)).diagnostics;
        assert!(wrong.iter().any(|d| d.code == *code), "{code}");
        assert!(wrong.iter().all(|d| d.code == *code), "{code}");
        let right = examples.next().expect(code);
        assert_eq!(lex(right).diagnostics, [], "{code}");
    }
}

/// Input that is slow with a careless lexer. The time limit is generous. The
/// point is that a quadratic algorithm would need minutes.
#[test]
fn long_inputs_are_fast() {
    let start = std::time::Instant::now();
    for piece in [
        "/*", "/*\n", "\"{", "'", "\"{\"", "{", ";", "a;", "é ", "@ ", "\"{a\n", "\"(", "“",
        "(\"a)\n", "_", "1.", "\\", "\"\\u{", "‘a", "'\"", "#", "# \n", "/**/", "\u{a0}",
    ] {
        lex(&piece.repeat(200_000));
    }
    let seconds = start.elapsed().as_secs();
    assert!(seconds < 60, "took {seconds} seconds");
}

/// Checks what must hold for every input at all.
fn check_invariants(source: &str) {
    let lexer = Lexer::new(source).run();

    // Tokens and comments come in order and don't overlap.
    let mut spans: Vec<Span> = lexer.comments.iter().map(|c| c.span).collect();
    let mut previous = 0;
    for token in &lexer.tokens {
        assert!(token.span.start >= previous, "{token:?} in {source:?}");
        previous = token.span.end;
        spans.push(token.span);
    }
    spans.sort_by_key(|span| (span.start, span.end));
    let mut covered = 0;
    for span in &spans {
        assert!(span.start >= covered, "{span:?} overlaps in {source:?}");
        // What is left out is space, or it was reported.
        for (at, c) in source[covered..span.start].char_indices() {
            let at = covered + at;
            let reported = (lexer.problems.iter()).any(|p| p.span.start <= at && at < p.span.end);
            let is_space = matches!(c, ' ' | '\t' | '\r' | '\n');
            let is_mark = at == 0 && c == '\u{feff}';
            assert!(
                is_space || is_mark || reported,
                "{c:?} at {at} is lost in {source:?}"
            );
        }
        covered = span.end;
    }
    assert_eq!(covered, source.len());

    // Strings and interpolations are balanced, whatever was missing.
    let mut open = Vec::new();
    for token in &lexer.tokens {
        match token.kind {
            StringStart | InterpolationStart => open.push(&token.kind),
            StringEnd => assert_eq!(open.pop(), Some(&StringStart), "{source:?}"),
            InterpolationEnd => assert_eq!(open.pop(), Some(&InterpolationStart), "{source:?}"),
            Text(_) => assert_eq!(open.last(), Some(&&StringStart), "{source:?}"),
            _ => assert_ne!(open.last(), Some(&&StringStart), "{source:?}"),
        }
    }
    assert!(open.is_empty(), "{source:?}");

    // Every message can be shown, and no fix has edits that overlap.
    let file = SourceFile::new("a.nwa", source);
    for diagnostic in habits::join(errors::explain(source, lexer.problems)) {
        render(&file, &diagnostic, Color::On);
        for mut help in diagnostic.help {
            help.edits.sort_by_key(|e| (e.span.start, e.span.end));
            for pair in help.edits.windows(2) {
                assert!(pair[0].span.end <= pair[1].span.start, "{source:?}");
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn any_text(source in "\\PC{0,60}") {
        check_invariants(&source);
    }

    /// Mostly pieces that mean something to the lexer, so that strange
    /// combinations turn up much more often than in random text.
    #[test]
    fn text_made_of_tricky_pieces(
        pieces in prop::collection::vec(
            prop::sample::select(vec![
                "\"", "\"", "\"", "{", "{", "}", "}", "\n", "\n", "\r\n", "\r", " ", " ", "\t",
                "\\", "\\u{", "\\u", "\\x4", "'", "“", "”", "‘", "//", "///", "/*", "*/", "*", "#",
                ";", "；", "(", ")", "[", "]", ",", ".", "..", "=", "&", "|", "-", "–", "→", "@",
                "0", "1", "0x", "0b", "0O", "e", "_", "9999999999999999999", "a", "Z", "ż", "и",
                "💀", "\u{301}", "\u{a0}", "\u{200b}", "\u{feff}", "\u{0}", "let", "｛", "｝",
            ]),
            0..40,
        )
    ) {
        check_invariants(&pieces.concat());
    }
}
