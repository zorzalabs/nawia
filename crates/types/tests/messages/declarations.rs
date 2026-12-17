//! Messages about declarations.

snapshots! {
    unknown_type: [
        "struct Player { name: Srting, scores: List<Int> }\n",
        "enum Shape { Circle(Float) }\nstruct Drawing { first: Circle }\n",
    ];
    unknown_type_many_times: [
        "struct A { x: Colour }\nstruct B { x: Colour, y: Array<Colour> }\nenum Color { Red }\n",
    ];
    declared_twice: [
        "struct Point { x: Int }\nenum Point { A }\n",
        "struct Option { x: Int }\n",
        "struct Point { x: Int, y: Int, x: Float }\n",
        "enum Move { Left, Right, Left(Int) }\n",
    ];
    contains_itself: [
        "struct Node { value: Int, next: Node }\n",
        "struct A { b: B }\nstruct B { c: C, n: Int }\nstruct C { a: A }\n",
    ];
    type_arguments: [
        "struct A { x: Array, y: Int<Int>, z: Result<Int> }\n",
        "struct A { x: B<Int> }\nstruct B { x: Int }\n",
    ];
    maps: ["struct A { x: Map<String, Int>, y: Map<Int, Int> }\n"];
}

#[test]
fn mistakes_that_the_parser_reported_are_not_reported_again() {
    let codes = |source: &str| -> Vec<&str> {
        let found = crate::diagnostics(source);
        found.iter().map(|d| d.code).collect()
    };
    let generic = "struct Box<T> { x: T, y: Array<T> }\nstruct A { x: Box<Int> }\n";
    assert_eq!(codes(generic), ["E0122"]);
    let lowercase = "struct point { x: int }\nstruct A { x: point, y: Point }\n";
    assert_eq!(codes(lowercase), ["E0114", "E0114"]);
}

#[test]
fn many_structs_in_a_row() {
    let mut source = String::new();
    for i in 0..20_000 {
        source.push_str(&format!("struct S{i} {{ x: S{} }}\n", i + 1));
    }
    source.push_str("struct S20000 { x: Int }\n");
    assert_eq!(crate::diagnostics(&source), []);
}
