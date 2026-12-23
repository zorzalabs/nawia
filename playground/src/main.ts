// The playground: an editor, the compiler running in this page, and a worker
// that runs the program. Nothing is sent to a server.

import { EditorView, basicSetup } from "codemirror";
import { Compartment, EditorState, Prec, type Extension } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { indentUnit, syntaxHighlighting, HighlightStyle } from "@codemirror/language";
import { tags } from "@lezer/highlight";
import { setDiagnostics, lintGutter, type Diagnostic, type Action } from "@codemirror/lint";
import { indentWithTab } from "@codemirror/commands";

import init, { build, check, format } from "../pkg/nawia_wasm.js";
import { indentation, nawia } from "./language";
import { lines, styled, summary, type Message } from "./messages";
import { decode, encode } from "./share";
import type { Job, Report } from "./protocol";
import { lessonIn, Tour } from "./tour";
import welcome from "./welcome.nwa?raw";
import "./style.css";

/// How deeply the interpreter may nest, for browsers without WebAssembly GC.
/// A worker has a small stack, about 1 MB, and code that has just been
/// loaded uses big frames. Measured with deep recursion, the stack held about
/// 1400 levels in Chromium and 550 in WebKit. Below that, the interpreter
/// stops a program with its own message, which shows the exact call. The
/// examples need at most about 100 levels. If the browser's stack is still
/// full first, the worker says the same thing about `main`.
const INTERPRETER_DEPTH = 400;

/// The examples of the repository, by name.
const examples: Record<string, string> = Object.fromEntries(
  Object.entries(
    import.meta.glob("../../examples/*.nwa", {
      query: "?raw",
      import: "default",
      eager: true,
    }) as Record<string, string>,
  ).map(([path, code]) => [path.replace(/^.*\/|\.nwa$/g, ""), code]),
);

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const runButton = $<HTMLButtonElement>("run");
const stopButton = $<HTMLButtonElement>("stop");
const formatButton = $<HTMLButtonElement>("format");
const shareButton = $<HTMLButtonElement>("share");
const themeButton = $<HTMLButtonElement>("theme");
const exampleSelect = $<HTMLSelectElement>("example");
const output = $<HTMLPreElement>("output");
const status = $("status");
const messageList = $<HTMLOListElement>("messages");
const summaryText = $("summary");

const DRAFT = "nawia-draft";

// The editor.

const highlight = HighlightStyle.define([
  { tag: tags.keyword, class: "t-keyword" },
  { tag: tags.atom, class: "t-atom" },
  { tag: tags.number, class: "t-number" },
  { tag: tags.string, class: "t-string" },
  { tag: tags.comment, class: "t-comment" },
  { tag: tags.typeName, class: "t-type" },
  { tag: tags.function(tags.variableName), class: "t-function" },
  { tag: tags.operator, class: "t-operator" },
]);

let checkTimer: number | undefined;

// On a phone, long lines wrap instead of scrolling the code sideways.
const narrow = matchMedia("(max-width: 820px)");
const wrapping = new Compartment();
const wrapFor = () => (narrow.matches ? EditorView.lineWrapping : []);

const extensions: Extension[] = [
  basicSetup,
  nawia,
  indentation,
  syntaxHighlighting(highlight),
  indentUnit.of("  "),
  EditorState.tabSize.of(2),
  lintGutter(),
  wrapping.of(wrapFor()),
  Prec.highest(
    keymap.of([
      { key: "Mod-Enter", run: () => (run(), true) },
      { key: "Shift-Alt-f", run: () => (tidy(), true) },
      { key: "Escape", run: () => (worker ? (stop(), true) : false) },
    ]),
  ),
  keymap.of([indentWithTab]),
  EditorView.updateListener.of((update) => {
    if (!update.docChanged) return;
    clearTimeout(checkTimer);
    checkTimer = window.setTimeout(checkNow, 250);
    const source = update.state.doc.toString();
    exampleSelect.value = nameOf(source);
    tour.changed(source);
    // What someone writes is kept, but a lesson must not take its place.
    if (tour.running) return;
    try {
      localStorage.setItem(DRAFT, source);
    } catch {
      // A private window may have no storage. Then nothing is kept.
    }
  }),
  EditorView.contentAttributes.of({ "aria-label": "Code of the program" }),
];

const view = new EditorView({
  parent: $("editor"),
  state: EditorState.create({ doc: "", extensions }),
});

narrow.addEventListener("change", () => {
  view.dispatch({ effects: wrapping.reconfigure(wrapFor()) });
  // The messages, wrapped for the new width.
  checkNow();
});

function code(): string {
  return view.state.doc.toString();
}

function setCode(text: string) {
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
}

/// The last code typed in this browser, or the program for a first visit.
function draft(): string {
  try {
    return localStorage.getItem(DRAFT) ?? welcome;
  } catch {
    // No storage, so no draft.
    return welcome;
  }
}

/// Shows another program, and nothing of what the one before it printed.
function open(source: string) {
  stop();
  setCode(source);
  const hint = document.createElement("span");
  hint.className = "hint";
  hint.textContent = "Press Run to see what the program prints.";
  output.replaceChildren(hint);
  setStatus("", "");
  checkNow();
}

const tour = new Tour({ code, show: open, leave: () => open(draft()) });

// Messages.

/// Checks the code and shows what is wrong, in the editor and in the list.
function checkNow() {
  clearTimeout(checkTimer);
  show(JSON.parse(check(code())) as Message[]);
}

function show(messages: Message[]) {
  const length = view.state.doc.length;
  const clamp = (n: number) => Math.min(Math.max(n, 0), length);
  const diagnostics: Diagnostic[] = [];
  for (const message of messages) {
    const severity = message.severity === "warning" ? "warning" : "error";
    diagnostics.push({
      from: clamp(message.main.from),
      to: clamp(message.main.to),
      severity,
      source: message.code,
      message: message.title,
      renderMessage: () => rendered(message),
      actions: fixes(message),
    });
    // The other places that explain it, with their own words.
    for (const other of message.others) {
      diagnostics.push({
        from: clamp(other.from),
        to: clamp(other.to),
        severity: "info",
        markClass: "cm-nawia-other",
        source: message.code,
        message: other.text === "" ? message.title : `${other.text} (${message.title})`,
      });
    }
  }
  view.dispatch(setDiagnostics(view.state, diagnostics));

  summaryText.textContent = summary(messages);
  messageList.replaceChildren(
    ...messages.map((message) => {
      const item = document.createElement("li");
      item.className = `message ${message.severity}`;
      item.tabIndex = 0;
      item.title = "Show this place in the code";
      item.append(rendered(message), ...fixButtons(message));
      const go = () => {
        const from = clamp(message.main.from);
        view.dispatch({
          selection: { anchor: from, head: clamp(message.main.to) },
          effects: EditorView.scrollIntoView(from, { y: "center" }),
        });
        view.focus();
      };
      item.addEventListener("click", (event) => {
        // Selecting text in the message should not jump.
        if (window.getSelection()?.toString() === "") go();
        event.stopPropagation();
      });
      item.addEventListener("keydown", (event) => {
        if (event.key === "Enter") go();
      });
      return item;
    }),
  );
}

function rendered(message: Message): HTMLElement {
  const pre = document.createElement("pre");
  pre.className = "rendered";
  pre.append(lines(narrow.matches ? message.narrow : message.text));
  return pre;
}

/// A button for each help that comes with exact edits.
function fixes(message: Message): Action[] {
  return message.help
    .filter((help) => help.edits.length > 0)
    .map((help) => ({
      name: help.message.length <= 48 ? help.message : "apply this fix",
      apply(view: EditorView) {
        view.dispatch({ changes: help.edits.map((e) => ({ from: e.from, to: e.to, insert: e.insert })) });
      },
    }));
}

/// The same fixes as buttons below a message, where a finger finds them too.
function fixButtons(message: Message): HTMLElement[] {
  const actions = fixes(message);
  return actions.map((action) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "fix";
    button.textContent = actions.length === 1 ? "Apply the fix" : `Apply: ${action.name}`;
    button.addEventListener("click", (event) => {
      event.stopPropagation();
      action.apply(view, 0, 0);
      checkNow();
    });
    return button;
  });
}

// Running.

let worker: Worker | undefined;
let started = 0;
let canCompile: boolean | undefined;

/// Whether this browser can run what the compiler makes. A page address
/// with `?engine=interpreter` asks for the interpreter, to test it.
function engineFor(module: Uint8Array): Job["engine"] {
  if (new URLSearchParams(location.search).get("engine") === "interpreter") return "interpreter";
  canCompile ??= WebAssembly.validate(module as BufferSource);
  return canCompile ? "compiled" : "interpreter";
}

function run() {
  stop();
  output.replaceChildren();
  const source = code();
  const result = build(source);
  const messages = JSON.parse(result.messages) as Message[];
  const module = result.module;
  const tooDeep = result.tooDeep;
  result.free();
  show(messages);
  // What `nawia run` writes first: the messages, and an empty line.
  if (messages.length > 0) {
    writeError(messages.map((m) => plainText(m.text)).join("\n"));
  }
  if (module === undefined) {
    setStatus("The program has mistakes, so it can't run yet.", "failed");
    return;
  }
  if (messages.length > 0) writeError("\n");

  const engine = engineFor(module);
  const job: Job =
    engine === "compiled"
      ? { engine, module, tooDeep }
      : { engine, source, maxDepth: INTERPRETER_DEPTH, tooDeep };
  worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
  worker.onmessage = (event: MessageEvent<Report>) => received(event.data);
  worker.onerror = (event) => {
    writeError(`error: the program could not start: ${event.message}\n`);
    finish("The program could not start.", "failed");
  };
  started = performance.now();
  runButton.disabled = true;
  stopButton.disabled = false;
  setStatus(engine === "compiled" ? "Running" : "Running in the interpreter", "running");
  worker.postMessage(job, engine === "compiled" ? [module.buffer] : []);
}

function received(report: Report) {
  switch (report.type) {
    case "out":
      writeOutput(report.text);
      break;
    case "err":
      writeError(report.text);
      break;
    case "tooLong":
      writeNote("The output is longer than a million characters, so the program was stopped.");
      break;
    case "end": {
      const seconds = ((performance.now() - started) / 1000).toFixed(2);
      if (report.code === 0) finish(`Finished in ${seconds} s`, "done");
      else if (report.code === 101) finish(`Stopped by a panic after ${seconds} s`, "failed");
      else finish(`Ended with exit code ${report.code} after ${seconds} s`, "failed");
      break;
    }
  }
}

function stop() {
  if (worker === undefined) return;
  worker.terminate();
  worker = undefined;
  writeNote("Stopped.");
  finish("Stopped", "stopped");
}

function finish(text: string, kind: string) {
  worker?.terminate();
  worker = undefined;
  runButton.disabled = false;
  stopButton.disabled = true;
  setStatus(text, kind);
}

function setStatus(text: string, kind: string) {
  status.textContent = text;
  status.dataset.kind = kind;
}

/// The text of a message without its colours, as `nawia run` writes it when
/// its errors don't go to a terminal.
function plainText(text: string): string {
  return text.replace(/\x1b\[[0-9;]*m/g, "");
}

function writeOutput(text: string) {
  const last = output.lastChild;
  // One long text node is much faster than thousands of small ones.
  if (last instanceof Text) last.appendData(text);
  else output.append(text);
  output.scrollTop = output.scrollHeight;
}

function writeError(text: string) {
  const span = document.createElement("span");
  span.className = "stderr";
  span.append(styled(text));
  output.append(span);
  output.scrollTop = output.scrollHeight;
}

function writeNote(text: string) {
  const span = document.createElement("span");
  span.className = "note";
  span.textContent = (output.textContent === "" ? "" : "\n") + text + "\n";
  output.append(span);
}

// Formatting, sharing and examples.

function tidy() {
  const source = code();
  const tidied = format(source);
  if (tidied === undefined) {
    setStatus("Fix the mistakes first, then the code can be formatted.", "failed");
    checkNow();
    return;
  }
  if (tidied !== source) {
    const head = Math.min(view.state.selection.main.head, tidied.length);
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: tidied },
      selection: { anchor: head },
    });
  }
  setStatus("Formatted", "done");
}

async function share() {
  const hash = await encode(code());
  history.replaceState(null, "", `#${hash}`);
  let copied = true;
  try {
    await navigator.clipboard.writeText(location.href);
  } catch {
    copied = false;
  }
  shareButton.textContent = copied ? "Link copied" : "Link is in the address bar";
  setTimeout(() => (shareButton.textContent = "Share"), 2500);
}

function nameOf(source: string): string {
  if (source === welcome) return "welcome";
  for (const [name, text] of Object.entries(examples)) if (text === source) return name;
  return "";
}

function fillExamples() {
  const option = (value: string, label: string) => {
    const element = document.createElement("option");
    element.value = value;
    element.textContent = label;
    return element;
  };
  const yours = option("", "Your program");
  yours.disabled = true;
  exampleSelect.append(
    yours,
    option("welcome", "Welcome"),
    ...Object.keys(examples)
      .sort()
      .map((name) => option(name, `Example: ${name}`)),
  );
  exampleSelect.addEventListener("change", () => {
    const name = exampleSelect.value;
    tour.end(true);
    history.replaceState(null, "", location.pathname + location.search);
    open(name === "welcome" ? welcome : examples[name]);
  });
}

/// The shortcuts, as this computer names its keys.
function nameKeys() {
  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
  runButton.title = `Run the program (${mac ? "Cmd" : "Ctrl"}+Enter)`;
  formatButton.title = `Tidy up the layout (Shift+${mac ? "Option" : "Alt"}+F)`;
}

// Light and dark.

function currentTheme(): "light" | "dark" {
  const chosen = document.documentElement.dataset.theme;
  if (chosen === "light" || chosen === "dark") return chosen;
  return matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function labelTheme() {
  // The button says what it switches to.
  themeButton.textContent = currentTheme() === "dark" ? "Light" : "Dark";
}

themeButton.addEventListener("click", () => {
  const next = currentTheme() === "dark" ? "light" : "dark";
  document.documentElement.dataset.theme = next;
  try {
    localStorage.setItem("nawia-theme", next);
  } catch {
    // Then the choice lasts until the page is closed.
  }
  labelTheme();
});
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", labelTheme);

// Start.

async function start() {
  labelTheme();
  nameKeys();
  fillExamples();
  setStatus("Loading the compiler", "running");
  runButton.disabled = true;
  formatButton.disabled = true;
  const [shared] = await Promise.all([decode(location.hash), init()]);
  const lesson = lessonIn(location.hash);
  if (lesson) tour.start(lesson);
  else setCode(shared.kind === "code" ? shared.code : draft());
  runButton.disabled = false;
  formatButton.disabled = false;
  setStatus("", "");
  if (shared.kind === "broken") {
    output.replaceChildren();
    writeNote(shared.reason);
  }
  checkNow();
  document.body.dataset.ready = "true";
}

runButton.addEventListener("click", run);
stopButton.addEventListener("click", stop);
formatButton.addEventListener("click", tidy);
shareButton.addEventListener("click", share);
// A link pasted into the address bar of an open playground changes only the
// part after `#`, and the page doesn't load again.
window.addEventListener("hashchange", async () => {
  const lesson = lessonIn(location.hash);
  if (lesson) return tour.start(lesson);
  const shared = await decode(location.hash);
  if (shared.kind === "code") tour.end(true);
  if (shared.kind === "code" && shared.code !== code()) setCode(shared.code);
  if (shared.kind === "broken") {
    output.replaceChildren();
    writeNote(shared.reason);
  }
});

start().catch((error) => {
  setStatus("The compiler could not be loaded.", "failed");
  writeError(`error: ${error}\n`);
});
