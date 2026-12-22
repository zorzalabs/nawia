//! The style, one rule at a time. Each snapshot shows code before and after.

use crate::formatted;

/// Shows each source above what the formatter makes of it.
fn show(sources: &[&str]) -> String {
    let mut out = String::new();
    for source in sources {
        if !out.is_empty() {
            out.push_str("\n==========\n\n");
        }
        out.push_str(source);
        out.push_str("\n----------\n\n");
        out.push_str(&formatted(source));
    }
    out
}

macro_rules! snapshots {
    ($($name:ident: $sources:expr;)*) => {
        $(
            #[test]
            fn $name() {
                insta::assert_snapshot!(show(&$sources));
            }
        )*
    };
}

snapshots! {
    spaces: [
        "fn   add(a:Int,b :Int)->Int{a+b}\n",
        "fn main(){\n        let x=1+2*3-(4/-5)\n  var   y:Array<Int>=[ 1,2 , 3 ]\ny[0]+=x%2\n    print( \"{x}\" )\n}\n",
        "fn f(g:fn(Int,Int)->Int,h:fn())->Map<String,Array<Option<Int>>>{[:]}\n",
        "fn f(a: Bool, b: Bool) -> Bool { !a&&!!b||a==b&&- -1< -2 }\n",
    ];
    blocks: [
        // A block on one line stays there. One on several lines stays open.
        "fn one() -> Int { 1 }\nfn two() -> Int {\n  2\n}\nfn nothing() { }\nfn also_nothing() {\n}\n",
        "fn main() {\n  for i in 0..3 { print(3 - i) }\n  for i in 0..=3 {\n    print(i)\n  }\n  while true { break }\n}\n",
        // Two statements never share a line, so this one was already open.
        "fn main() { let x = 1\n  print(x) }\n",
        // Too long for one line.
        "fn describe(shape: Shape, scale: Float, name: String) -> String { \"{name}: {area(shape) * scale}\" }\n",
        "fn main() {\n  let double = fn(x: Int) -> Int { x * 2 }\n  let nothing = fn() {}\n  let block = { 1 }\n}\n",
        // A block that is too long opens, before the call inside of it does.
        "fn top(counts: Map<String, Int>, least: Int) {\n  for (word, count) in counts.entries() { if count >= least && word.length() > 1 { entries.push(Entry { word: word, count: count }) } }\n}\n",
        "fn main() {\n  while index < names.length() && names[index] != wanted { found.push(Entry { name: names[index], place: index }) }\n}\n",
        "fn main() {\n  let size = if shape.width > shape.height { area(Rectangle { width: shape.width, height: 1.0 }) } else { 0.0 }\n}\n",
        "fn main() {\n  names.each(fn(name) { print(describe(Person { name: name, age: ages[name], town: \"Gdynia\" })) })\n}\n",
    ];
    lists: [
        // On one line if it fits.
        "fn main() {\n  let xs = [1,\n    2,\n    3]\n  print(max(1,\n  2))\n}\n",
        // One item per line if it doesn't.
        "fn main() {\n  let names = [\"Mokosz\", \"Weles\", \"Perun\", \"Swarog\", \"Dadzbog\", \"Strzybog\", \"Chors\"]\n  let total = add_all_of_them(first_number, second_number, third_number, fourth_number)\n}\n",
        // A list that starts on a new line stays open.
        "fn main() {\n  let xs = [\n    1, 2,\n    3]\n  let p = Point {\n    x: 1.0, y: 2.0 }\n  let q = Point { x: 1.0,\n    y: 2.0 }\n}\n",
        "fn main() {\n  let empty = [ ]\n  let none = [ : ]\n  let ages = [\"Ada\":36,\"Alan\" : 41]\n  let unit = ( )\n  f( )\n}\n",
        // Empty lines stay in a list that is spread out.
        "let primes = [\n  2, 3,\n\n\n  5,\n  7\n]\n",
    ];
    declarations: [
        "struct Point{x:Float,y:Float}\nenum Shape{Circle(Point,Float),Rect(Point,Point),Empty}\n",
        "struct Player {\n  name: String, score: Int }\nenum Light {\n  Red, Green\n}\n",
        "struct Settings { width: Int, height: Int, title: String, is_full_screen: Bool, volume: Float }\n",
        "fn withdraw(account: Account, amount: Int, reason: String) -> Result<Account, BankError> {\n  Ok(account)\n}\n",
        "fn f(\n  a: Int) {}\n",
    ];
    empty_lines: [
        // Declarations of one line may stand together. Longer ones stand apart.
        "let width = 40\nlet height = 20\n\n\n\nlet cells = width * height\nstruct A { x: Int }\nstruct B { y: Int }\nfn one() -> Int { 1 }\nfn main() {\n  print(one())\n}\nfn two() -> Int { 2 }\n",
        // One empty line stays, more become one, and none at the edges.
        "fn main() {\n\n  let a = 1\n\n\n\n  let b = 2\n  let c = 3\n\n}\n",
        "fn f(x: Int) -> Int {\n  match x {\n\n    0 => 1,\n\n\n    _ => 2,\n\n  }\n}\n",
    ];
    calls_with_closures: [
        // The last value may open on the first line.
        "fn count_long(words: Array<String>) -> Int {\n  var count = 0\n  words.each(fn(w) {\n    if w.length() > 8 { count += 1 }\n  })\n  count\n}\n",
        "fn main() {\n  let total = numbers.fold(0, fn(sum, number) { sum + number * number + offset_of_the_number })\n}\n",
        "fn main() {\n  run(first, fn() { print(1) }, fn() {\n    print(2)\n  })\n}\n",
        "fn main() {\n  print([\"a very long piece of text\", \"another very long piece of text\", \"and one more\"])\n  let p = Some(Point { x: 1.0000000000001, y: 2.0000000000002, z: 3.0000000000003, w: 4.0 })\n}\n",
        "fn main() {\n  print(\"one long piece of text that can't be split, so it stays on its line as it is\")\n}\n",
        "fn main() {\n  let x = wrap(match value {\n    Some(n) => n\n    None => 0\n  })\n}\n",
    ];
    chains: [
        "fn adults(people: Array<Person>) -> Array<String> {\n  people\n    .filter(fn(p) { p.age >= 18 })\n    .map(fn(p) { p.name })\n}\n",
        "fn adults(people: Array<Person>) -> Array<String> {\n  people.filter(fn(p) { p.age >= 18 }).map(fn(p) { p.name })\n}\n",
        "fn main() {\n  let names = people.filter(fn(person) { person.age >= 18 }).map(fn(person) { person.name }).sorted()\n  let n = game.board.cells[0][1].neighbours().length()\n  let first = text.trim().split(\",\").first()?.parse_int()?\n}\n",
        "fn main() {\n  let x = config.\n    server.port\n  let y = open(\"Weles\")\n    .deposit(50).deposit(20)\n}\n",
    ];
    operators: [
        "fn main() {\n  let total = first_price * first_count + second_price * second_count + third_price * third_count\n  let ok = is_ready && (has_started || can_start_now) && !is_finished && number_of_players > 1\n}\n",
        "fn main() {\n  if is_ready && has_started && number_of_players > 1 && number_of_players < most_players { start() }\n  while position < length_of_the_text && text_as_characters[position] != closing_quote {\n    position += 1\n  }\n}\n",
        "fn main() {\n  let x = a +\n    b\n  let y = a\n    + b\n}\n",
        // In the start of a loop or an `if`, the lines of a chain keep away
        // from the block.
        "fn main() {\n  for word in text.to_lower().split(\" \").filter(fn(w) { !w.is_empty() }).map(fn(w) { w.trim() }) {\n    print(word)\n  }\n  if words\n    .filter(is_long).length() > 3 { print(1) }\n}\n",
    ];
    conditions: [
        "fn sign(n: Int) -> String {\n  if n < 0 { \"minus\" } else if n == 0 { \"zero\" } else { \"plus\" }\n}\n",
        "fn sign(n: Int) -> String {\n  if n < 0 { \"minus\" } else if n == 0 {\n    \"zero\" } else { \"plus\" }\n}\n",
        "fn sign(n: Int) -> String {\n  if n < 0 { \"a number below zero\" } else if n == 0 { \"exactly zero\" } else { \"above\" }\n}\n",
        "fn main() {\n  if a {\n  }\n  else {\n  }\n  if p == Point { x: 1.0, y: 2.0 } { print(1) }\n}\n",
    ];
    matches: [
        "fn describe(n: Int) -> String {\n  match n { 0 => \"zero\", 1|2|3 => \"a few\"\n    4..=99 => \"many\"\n    n if n<0 => \"less than nothing\", _ => \"too many to count\" }\n}\n",
        "fn area(s: Shape) -> Float {\n  match s {\n    Circle(_,r) => { pi * r * r }\n    Rect(a, b) => {\n      let w = b.x - a.x\n      w * (b.y - a.y)\n    },\n    Shape.Empty => 0.0\n  }\n}\n",
        "fn f(p: Point, o: Option<Option<Int>>) {\n  match p { Point{x:0,y} => 1, Point { x , .. } => 2, Point{..} => 3 }\n  match o { Some(Some(- 1)) | Some(None) => 1, Some(Some(1 .. 10)) => 2, _ => 3 }\n  match n {}\n}\n",
        "fn f(m: Move) -> Int {\n  match m {\n    VeryLongVariantNumberOne(steps) | VeryLongVariantNumberTwo(steps) | VeryLongVariantNumberThree(steps) => steps,\n    _ => 0,\n  }\n}\n",
    ];
    strings_and_numbers: [
        "let a = 1_000_000\nlet b = 0xFF\nlet c = 0b1010\nlet d = 2.5E-3\nlet e = 1e9\nlet f = -9223372036854775808\nlet g = 007\n",
        "fn main() {\n  print(\"hello {  names.join( \", \" )  }, you are {names.length()+1} people\")\n  print(\"tab\\tquote\\\" brace \\{ \\u{1F480}   spaces   stay\")\n  print(\"{if a {1} else {2}} and {xs.map(fn(x){x*2})}\")\n}\n",
    ];
    maps_and_loops: [
        "fn main() {\n  var counts:Map<String,Int>=[:]\n  for (name,age) in ages.entries() { print(\"{name} is {age}\") }\n  for ( _ , v ) in m.entries() {\n    print(v)\n  }\n  for _ in 0 .. 10 { tick() }\n  for i in start+1 ..= end*2 { tick() }\n}\n",
    ];
    comments: [
        // Above code, and at the ends of lines.
        "// The start.\n\n/// Adds.\nfn add(a: Int, b: Int) -> Int {\n  // First this.\n  let sum = a + b // the sum\n  sum   // done\n}\n// The end.\n",
        // Comments at the ends of lines that follow each other line up.
        "fn copies() {\n  let before = [1, 2, 3]\n  var after = before\n  after.push(4)\n  print(before) // [1, 2, 3]\n  print(after) // [1, 2, 3, 4]\n\n  print(1) // alone\n}\n",
        // In lists.
        "let xs = [\n  1, // one\n  // before two\n  2,\n  3\n  // the end\n]\nenum Shape {\n  /// Round.\n  Circle(Float), // r\n  Square(Float),\n}\n",
        "fn main() {\n  let total = add(1, // the first\n    2)\n  f(// why\n  )\n}\n",
        // After a brace, and alone in a block.
        "fn main() { // start\n  if a { // then\n    b()\n  } else {\n    // nothing to do\n  }\n  // the end\n}\n",
        // Where code goes on after a comment, the comment moves above.
        "fn main() {\n  let ok = a && // because\n    b\n  let x = match y { // look\n    1 => 2, // two\n    // otherwise\n    _ => 3\n  }\n}\n",
        "fn main() {\n  people\n    // only adults\n    .filter(is_adult)\n    .map(name) // their names\n}\n",
        "//no space\n////four\n///doc\nlet x = 1 //x\n",
    ];
}
