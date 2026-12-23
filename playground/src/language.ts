// Highlighting for Nawia in the editor. It follows the lexer in
// `crates/syntax/src/lexer`: the same keywords, strings with `{code}` inside
// them, and `//` comments. A type or a variant starts with a capital letter,
// which is a rule of the language, so it can be coloured as one.

import { indentService, StreamLanguage, type StringStream } from "@codemirror/language";

const KEYWORDS = new Set([
  "break", "continue", "else", "enum", "fn", "for", "if", "in", "let", "match",
  "return", "struct", "var", "while",
]);

const ATOMS = new Set(["true", "false"]);

/// Where the reader is: in code, or in a string. Code inside of `{ }` in a
/// string is code again, and it can hold strings of its own.
type Mode = { kind: "code"; braces: number } | { kind: "string" };

interface State {
  modes: Mode[];
}

function top(state: State): Mode {
  return state.modes[state.modes.length - 1];
}

function code(stream: StringStream, state: State): string | null {
  if (stream.eatSpace()) return null;
  if (stream.match("//")) {
    stream.skipToEnd();
    return "comment";
  }
  if (stream.eat('"')) {
    state.modes.push({ kind: "string" });
    return "string";
  }
  const mode = top(state);
  if (stream.eat("{")) {
    if (mode.kind === "code") mode.braces++;
    return "brace";
  }
  if (stream.eat("}")) {
    if (mode.kind === "code") {
      // The end of the code in a string, and back to the string.
      if (mode.braces === 0 && state.modes.length > 1) {
        state.modes.pop();
        return "string";
      }
      mode.braces = Math.max(0, mode.braces - 1);
    }
    return "brace";
  }
  if (stream.match(/^0x[0-9a-fA-F_]+|^0b[01_]+|^[0-9][0-9_]*(\.[0-9][0-9_]*)?([eE][+-]?[0-9]+)?/)) {
    return "number";
  }
  const word = stream.match(/^[A-Za-z_][A-Za-z0-9_]*/);
  if (word) {
    const text = (word as RegExpMatchArray)[0];
    if (KEYWORDS.has(text)) return "keyword";
    if (ATOMS.has(text)) return "atom";
    if (/^[A-Z]/.test(text)) return "typeName";
    // A name with `(` behind it is called.
    if (stream.peek() === "(") return "variableName.function";
    return "variableName";
  }
  if (stream.match(/^(->|=>|==|!=|<=|>=|&&|\|\||\.\.=|\.\.|[-+*\/%<>=!?|.:,])/)) {
    return "operator";
  }
  stream.next();
  return null;
}

function string(stream: StringStream, state: State): string {
  while (!stream.eol()) {
    const next = stream.next();
    if (next === "\\") {
      stream.next();
    } else if (next === '"') {
      state.modes.pop();
      return "string";
    } else if (next === "{") {
      // The code starts behind the `{`. Mark the `{` as part of the string.
      state.modes.push({ kind: "code", braces: 0 });
      return "string";
    }
  }
  // A string ends with its line, even if its quote is missing.
  state.modes.pop();
  return "string";
}

export const nawia = StreamLanguage.define<State>({
  name: "nawia",
  startState: () => ({ modes: [{ kind: "code", braces: 0 }] }),
  copyState: (state) => ({ modes: state.modes.map((mode) => ({ ...mode })) }),
  token(stream, state) {
    if (top(state).kind === "string") return string(stream, state);
    return code(stream, state);
  },
  blankLine(state) {
    // A string never goes on to the next line.
    while (state.modes.length > 1 && top(state).kind === "string") state.modes.pop();
  },
  languageData: {
    commentTokens: { line: "//" },
    closeBrackets: { brackets: ["(", "[", "{", '"'] },
    // A closing bracket at the start of a line moves back.
    indentOnInput: /^\s*[}\])]$/,
  },
});

/// How far a new line starts to the right: as far as the line before it, and
/// one step more behind an open bracket. `nawia fmt` does the same.
export const indentation = indentService.of((context, pos) => {
  const { doc } = context.state;
  let line = doc.lineAt(pos);
  // On Enter, the line up to the cursor is the one before the new line.
  let before = "";
  if (context.simulatedBreak !== null) before = line.text.slice(0, pos - line.from);
  while (before.trim() === "" && line.number > 1) {
    line = doc.line(line.number - 1);
    before = line.text;
  }
  const start = before.match(/^ */)![0].length;
  const code = before.replace(/\/\/.*$/, "").trimEnd();
  const opens = /[{([]$/.test(code) ? context.unit : 0;
  const closes = /^\s*[}\])]/.test(context.textAfterPos(pos)) ? context.unit : 0;
  return Math.max(0, start + opens - closes);
});
