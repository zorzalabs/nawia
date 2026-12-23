// The lessons of the tour, in order. Each one has a program that works and
// the same program with one mistake in it, in the files next to this one:
// `maps.nwa` and `maps.mistake.nwa`. The tests of the command line run them
// all, so the text here can count on what they print.

export interface Lesson {
  /// The name of the files, and of the lesson in the address: `#tour=maps`.
  name: string;
  title: string;
  /// Paragraphs. Words in backticks are shown as code.
  text: string[];
  /// What the mistake is, and what to look at in its message.
  mistake: string;
}

export interface Program {
  code: string;
  mistake: string;
}

const files = import.meta.glob("./*.nwa", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

export function program(lesson: Lesson): Program {
  return {
    code: files[`./${lesson.name}.nwa`],
    mistake: files[`./${lesson.name}.mistake.nwa`],
  };
}

export const lessons: Lesson[] = [
  {
    name: "hello",
    title: "Hello, world",
    text: [
      "Every program starts in the function `main`. `print` writes a value and a new line. There are no semicolons.",
      "Press Run to start it. Then make the mistake below: each lesson has one, because the messages are the best part of Nawia.",
    ],
    mistake: "The quote at the end of the text is missing. The message marks where the text starts, and shows the line as it should be.",
  },
  {
    name: "variables",
    title: "Names for values",
    text: [
      "`let` gives a value a name, for good. `var` makes a variable that can change. The compiler works out the types.",
      "A text can hold any code between `{` and `}`.",
    ],
    mistake: "`bugs` is made with `let`, and changes later. The message shows both places: where it changes, and where it was made.",
  },
  {
    name: "types",
    title: "Types stay apart",
    text: [
      "`Int` is a whole number, `Float` has a fraction, `String` is text, `Bool` is `true` or `false`. No value turns into another type by itself, so you write each change of type yourself.",
      "Not every text is a number. That is why `parse_int` needs a plan for when it isn't: here, 0.",
    ],
    mistake: "A Float times an Int. The message names the type of each side, and how to turn one into the other.",
  },
  {
    name: "functions",
    title: "Functions",
    text: [
      "A function says which types it takes and, after `->`, which type it gives back. The last value in it is the result, so `return` is only for leaving early. An `if` has a value too.",
      "`48.gcd(36)` is another way to write `gcd(48, 36)`. It works for every function.",
    ],
    mistake: "The `if` has no `else`. The function promised an Int, so the message asks: what if the condition is false?",
  },
  {
    name: "loops",
    title: "Choices and loops",
    text: [
      "`for` walks through a range or an array. `1..=15` includes the 15, and `1..15` stops before it. `while` goes on as long as its condition is true.",
      "`+=` changes a variable by an amount. An `if` can sit on the right side of `=`.",
    ],
    mistake: "A typo in the word `while`. In many languages that gives a list of strange errors. Here it gives one, with the right word.",
  },
  {
    name: "arrays",
    title: "Arrays",
    text: [
      "An array holds many values of one type, and it can grow. Indexes start at 0.",
      "`let before = scores` acts like a copy: later changes to `scores` don't reach it. That is true for every value in Nawia. It costs nothing until one of the two changes.",
    ],
    mistake: "A typo in the name of a method. The compiler knows which methods an array has, and which one is close.",
  },
  {
    name: "closures",
    title: "Functions as values",
    text: [
      "`fn(word) { ... }` is a function without a name. You can pass it to another function, such as `filter`, `map` or `each`.",
      "It can use the variables around it, and change a `var`, as the count of letters shows. A line that starts with a dot goes on with the line above.",
    ],
    mistake: "The arrow of JavaScript. The compiler knows habits from other languages, and shows how Nawia writes the same thing.",
  },
  {
    name: "structs",
    title: "Structs",
    text: [
      "A struct puts values with names together in one type. You make one by naming every field, and `print` can show it.",
      "Changing a field needs a `var`.",
    ],
    mistake: "One field has no value. There is no `null` that could fill the hole, so the compiler says which field is missing.",
  },
  {
    name: "enums",
    title: "Enums and match",
    text: [
      "An enum is one of several things, and each can carry its own values. `match` looks at which one it is and takes the values out.",
      "A `match` has to cover every case. If you add a shape later, the compiler shows you every place that doesn't know it yet.",
    ],
    mistake: "The case for `Rect` is gone. The message names what is missing and writes a line for you.",
  },
  {
    name: "maps",
    title: "Maps",
    text: [
      "A map keeps a value for each key. `[:]` is an empty one. It remembers the order in which the keys came.",
      "`counts.get(word)` looks for a key that may not be there yet, and `unwrap_or(0)` says what to use then. `entries()` gives each key with its value.",
    ],
    mistake: "The loop walks over the map itself. The message marks both the two names and the map, and knows which method was meant.",
  },
  {
    name: "option",
    title: "Something may be missing",
    text: [
      "There is no `null` in Nawia. A value that may be missing is an `Option`: `Some(value)` or `None`. The type says so, and nobody can forget it.",
      "`match` handles both cases. `unwrap_or` is the short way when there is a good value to use instead.",
    ],
    mistake: "The program uses an `Option` as if the value were always there. The message says what the type is, and names two ways to go on.",
  },
  {
    name: "result",
    title: "Something may fail",
    text: [
      "There are no exceptions. A function that can fail returns a `Result`: `Ok(value)` or `Err(error)`. You see it in the type.",
      "`?` after a call takes the value out of `Ok`. If it is an `Err`, the function returns that error at once.",
    ],
    mistake: "The first payment can fail, and nobody looks at how it went. In most languages this bug stays silent. Here the program doesn't start.",
  },
  {
    name: "panics",
    title: "When a program has to stop",
    text: [
      "Some mistakes show only when the program runs: a position outside an array, a number that gets too big, a division by zero. Then the program stops, with a message as exact as the others.",
      "That was the tour. The list of [every method](https://github.com/zorzalabs/nawia/blob/main/docs/LIBRARY.md) and [the whole language](https://github.com/zorzalabs/nawia/blob/main/docs/SPEC.md) are on GitHub.",
    ],
    mistake: "The average of no numbers at all. The compiler can't know that, so press Run. The output shows which division it was, and its two numbers.",
  },
];
