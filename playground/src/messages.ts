// Messages of the compiler, as the page shows them.
//
// Each message comes from the compiler twice: as data (places, labels, help
// with exact edits) for the editor, and as the text that the command line
// prints, with the colour codes of a terminal. The page shows that text, so
// nothing of a message is lost: the marks below the code, the explanation,
// and every `help:` line with the code as it looks after the fix.

/// A place in the editor, in UTF-16 units as JavaScript counts them.
export interface Place {
  from: number;
  to: number;
  text: string;
}

export interface Edit {
  from: number;
  to: number;
  insert: string;
}

export interface Help {
  message: string;
  edits: Edit[];
}

export interface Message {
  severity: "error" | "warning" | "panic";
  code: string;
  title: string;
  main: Place;
  others: Place[];
  explanation?: string;
  help: Help[];
  /// The rendered message, with terminal colour codes.
  text: string;
  /// The same, with its words wrapped for a phone.
  narrow: string;
}

/// The styles that the renderer uses, by their terminal code. See `ansi` in
/// `crates/diagnostics/src/render.rs`.
const STYLES: Record<string, string> = {
  "1;31": "m-error",
  "1;33": "m-warning",
  "1": "m-bold",
  "36": "m-other",
  "1;32": "m-help",
  "2": "m-quiet",
};

/// Turns text with terminal colour codes into elements. Text without codes,
/// such as the message of a panic in a compiled program, gets the colours
/// that the start of its lines makes clear.
export function styled(text: string): DocumentFragment {
  const out = document.createDocumentFragment();
  if (!text.includes("\x1b[")) {
    plain(out, text);
    return out;
  }
  const pattern = /\x1b\[([0-9;]*)m/g;
  let at = 0;
  let style: string | undefined;
  for (const match of text.matchAll(pattern)) {
    add(out, text.slice(at, match.index), style);
    style = match[1] === "0" || match[1] === "" ? undefined : STYLES[match[1]];
    at = match.index + match[0].length;
  }
  add(out, text.slice(at), style);
  return out;
}

/// A message as lines that keep their indent when they wrap: a line that
/// starts with spaces starts that far to the right instead, so its next
/// line starts there too. On a phone, a long `help:` line then wraps below
/// its own words and not at the left edge. Where nothing wraps, it looks
/// exactly like the text of the terminal.
export function lines(text: string): DocumentFragment {
  const out = document.createDocumentFragment();
  for (const line of text.replace(/\n$/, "").split("\n")) {
    const indent = plainLength(line.match(/^(?:\x1b\[[0-9;]*m| )*/)![0]);
    const element = document.createElement("span");
    element.className = "line";
    element.style.paddingLeft = `${indent}ch`;
    element.append(styled(withoutIndent(line)));
    out.append(element);
  }
  return out;
}

function plainLength(text: string): number {
  return text.replace(/\x1b\[[0-9;]*m/g, "").length;
}

/// The line without the spaces at its start, but with any colour codes
/// between them, which may also colour what follows.
function withoutIndent(line: string): string {
  const start = line.match(/^(?:\x1b\[[0-9;]*m| )*/)![0];
  return start.replace(/ /g, "") + line.slice(start.length);
}

function add(out: DocumentFragment, text: string, style: string | undefined) {
  if (text === "") return;
  if (style === undefined) {
    out.append(text);
    return;
  }
  const span = document.createElement("span");
  span.className = style;
  span.textContent = text;
  out.append(span);
}

/// Colours for a message that came without them.
function plain(out: DocumentFragment, text: string) {
  for (const line of text.split(/(?<=\n)/)) {
    let match: RegExpMatchArray | null;
    if ((match = line.match(/^(panic|error(?:\[\w+\])?)(:.*)$/s))) {
      add(out, match[1], "m-error");
      add(out, match[2], "m-bold");
    } else if ((match = line.match(/^(warning(?:\[\w+\])?)(:.*)$/s))) {
      add(out, match[1], "m-warning");
      add(out, match[2], "m-bold");
    } else if ((match = line.match(/^(  )(help:)(.*)$/s))) {
      add(out, match[1], undefined);
      add(out, match[2], "m-help");
      add(out, match[3], undefined);
    } else if ((match = line.match(/^(\s+(?:\d+\s*)?\|)( *)([\^]+)(.*)$/s))) {
      // The line below the code with the mark of the main place.
      add(out, match[1], "m-quiet");
      add(out, match[2], undefined);
      add(out, match[3] + match[4], "m-error");
    } else if ((match = line.match(/^(\s+(?:\d+\s*)?\||\s+\.\.\.)(.*)$/s))) {
      add(out, match[1], "m-quiet");
      add(out, match[2], undefined);
    } else if ((match = line.match(/^(  \S+:\d+:\d+)(\n?)$/s))) {
      add(out, match[1], "m-quiet");
      add(out, match[2], undefined);
    } else {
      add(out, line, undefined);
    }
  }
}

/// How many errors and warnings there are, in words.
export function summary(messages: Message[]): string {
  const errors = messages.filter((m) => m.severity === "error").length;
  const warnings = messages.filter((m) => m.severity === "warning").length;
  const count = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  if (errors === 0 && warnings === 0) return "No mistakes found";
  if (warnings === 0) return count(errors, "error");
  if (errors === 0) return count(warnings, "warning");
  return `${count(errors, "error")} and ${count(warnings, "warning")}`;
}
