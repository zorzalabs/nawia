// The tests of the extension. They run inside of VS Code, started by
// `run.mjs`, with a real `nawia lsp` behind it.
//
// There is no test framework here: a test is a name and a function, and
// they run one after the other.

import assert from "node:assert/strict";

import * as vscode from "vscode";

import type { Api, Status } from "../../src/extension";

const tests: [string, () => Promise<void>][] = [];

function test(name: string, body: () => Promise<void>): void {
  tests.push([name, body]);
}

/// What VS Code calls when it is ready.
export async function run(): Promise<void> {
  let failed = 0;
  for (const [name, body] of tests) {
    try {
      await body();
      console.log(`  ok    ${name}`);
    } catch (error) {
      failed += 1;
      console.log(`  FAIL  ${name}\n${error instanceof Error ? error.stack : String(error)}`);
    }
  }
  console.log(`\n${tests.length - failed} of ${tests.length} tests passed`);
  if (failed > 0) throw new Error(`${failed} tests failed`);
}

// Helpers.

async function api(): Promise<Api> {
  const extension = vscode.extensions.getExtension<Api>("zorzalabs.nawia");
  assert.ok(extension, "the extension is installed");
  return extension.activate();
}

function folder(): vscode.Uri {
  const folders = vscode.workspace.workspaceFolders;
  assert.ok(folders, "the tests run in a folder");
  return folders[0].uri;
}

/// Writes a file into the folder and opens it in the editor.
async function open(name: string, text: string): Promise<vscode.TextDocument> {
  const uri = vscode.Uri.joinPath(folder(), name);
  await vscode.workspace.fs.writeFile(uri, new TextEncoder().encode(text));
  const document = await vscode.workspace.openTextDocument(uri);
  await vscode.window.showTextDocument(document);
  return document;
}

/// Waits until something is true, and gives it back.
type Maybe<T> = T | undefined | false;

async function until<T>(what: string, look: () => Maybe<T> | Promise<Maybe<T>>): Promise<T> {
  const end = Date.now() + 20_000;
  for (;;) {
    const found = await look();
    if (found !== undefined && found !== false) return found;
    if (Date.now() > end) throw new Error(`waited too long for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
}

/// The messages of a file, once they are as expected.
function messages(
  document: vscode.TextDocument,
  what: string,
  fits: (found: vscode.Diagnostic[]) => boolean,
): Promise<vscode.Diagnostic[]> {
  return until<vscode.Diagnostic[]>(what, () => {
    const found = vscode.languages.getDiagnostics(document.uri);
    return fits(found) && found;
  });
}

/// The place of a piece of the text, or of the `|` in a piece.
function place(document: vscode.TextDocument, piece: string): vscode.Position {
  const at = piece.indexOf("|");
  const start = document.getText().indexOf(piece.replace("|", ""));
  assert.ok(start >= 0, `\`${piece}\` is in the text`);
  return document.positionAt(start + Math.max(at, 0));
}

async function replaceAll(document: vscode.TextDocument, text: string): Promise<void> {
  const edit = new vscode.WorkspaceEdit();
  const whole = new vscode.Range(document.positionAt(0), document.positionAt(document.getText().length));
  edit.replace(document.uri, whole, text);
  assert.ok(await vscode.workspace.applyEdit(edit));
}

function code(diagnostic: vscode.Diagnostic): string {
  const found = diagnostic.code;
  return typeof found === "object" ? String(found.value) : String(found);
}

const SCORES = `fn main() {
  let scores = [12, 7, 30]
  print(scores.lenght())
}
`;

const SHAPES = `struct Plot { name: String, area: Float }

/// How much a plot costs.
fn price(plot: Plot, each: Float) -> Float {
  plot.area * each
}

fn name(plot: Plot, short: Bool) -> String {
  if short { "plot" } else { plot.name }
}

fn double(n: Int) -> Int {
  n * 2
}

fn main() {
  let plot = Plot { name: "Meadow", area: 120.0 }
  print(plot.price(2.5))
  print(plot.name)
}
`;

// The tests.

test("a .nwa file is a Nawia file", async () => {
  const document = await open("language.nwa", SCORES);
  assert.equal(document.languageId, "nawia");
  assert.ok((await vscode.languages.getLanguages()).includes("nawia"));
});

test("the server starts", async () => {
  const status = await (await api()).status();
  assert.equal(status.kind, "running", JSON.stringify(status));
  assert.match((status as Extract<Status, { kind: "running" }>).version, /^\d+\.\d+\.\d+/);
});

test("messages come while typing, with all their words", async () => {
  const document = await open("scores.nwa", SCORES);
  const found = await messages(document, "the message", (found) => found.length === 1);
  const message = found[0];
  assert.equal(code(message), "E0304");
  assert.equal(message.source, "nawia");
  assert.equal(message.severity, vscode.DiagnosticSeverity.Error);
  assert.equal(document.getText(message.range), "lenght");
  assert.equal(
    message.message,
    "Array<Int> has no method called `lenght`\n" +
      "not a method of Array<Int>\n\n" +
      "help: did you mean `length`?",
  );
  // The code is a link to its entry in the list of all errors.
  assert.ok(typeof message.code === "object");
  assert.match(message.code.target.toString(), /docs\/ERRORS\.md#e0304/);

  // Typing more gives new messages, without saving.
  const edit = new vscode.WorkspaceEdit();
  edit.insert(document.uri, place(document, "print("), 'let n: Int = "one"\n  ');
  assert.ok(await vscode.workspace.applyEdit(edit));
  const more = await messages(document, "two messages", (found) => found.length >= 2);
  const errors = more.filter((message) => message.severity === vscode.DiagnosticSeverity.Error);
  assert.deepEqual(errors.map(code).sort(), ["E0301", "E0304"]);
  assert.ok(document.isDirty, "nothing was saved");
});

test("the other places of a message are shown too", async () => {
  const document = await open("places.nwa", "fn half(n: Int) -> Float {\n  n / 2.0\n}\n\nfn main() {\n  print(half(3))\n}\n");
  const found = await messages(document, "the message", (found) => found.length === 3);
  const main = found.find((message) => message.severity === vscode.DiagnosticSeverity.Error);
  assert.ok(main);
  assert.equal(code(main), "E0303");
  assert.match(main.message, /^`\/` doesn't work on an Int and a Float\n/);
  assert.match(main.message, /\n\nhelp: turn the Int into a Float$/);
  const related = main.relatedInformation ?? [];
  assert.deepEqual(related.map((other) => other.message), ["this is an Int", "this is a Float"]);
  assert.deepEqual(related.map((other) => document.getText(other.location.range)), ["n", "2.0"]);
  // Each one also has a hint at its own place.
  const hints = found.filter((message) => message.severity === vscode.DiagnosticSeverity.Hint);
  assert.deepEqual(hints.map((hint) => hint.message), ["this is an Int", "this is a Float"]);
});

test("a variable that is never used is faded", async () => {
  const document = await open("unused.nwa", "fn main() {\n  let unused = 1\n}\n");
  const found = await messages(document, "the warning", (found) => found.length === 1);
  assert.equal(found[0].severity, vscode.DiagnosticSeverity.Warning);
  assert.deepEqual(found[0].tags, [vscode.DiagnosticTag.Unnecessary]);
});

test("a suggestion with an edit is a quick fix", async () => {
  const document = await open("fix.nwa", SCORES);
  const found = await messages(document, "the message", (found) => found.length === 1);
  const all = await vscode.commands.executeCommand<vscode.CodeAction[]>(
    "vscode.executeCodeActionProvider",
    document.uri,
    found[0].range,
    vscode.CodeActionKind.QuickFix.value,
  );
  // The editor may add offers of its own, which have no edit yet.
  const actions = all.filter((action) => action.edit !== undefined);
  assert.deepEqual(actions.map((action) => action.title), ["Change to `length`"]);
  assert.equal(actions[0].isPreferred, true);
  assert.ok(actions[0].edit);
  assert.ok(await vscode.workspace.applyEdit(actions[0].edit));
  assert.equal(document.getText(), SCORES.replace("lenght", "length"));
  await messages(document, "no messages", (found) => found.length === 0);
});

test("hover shows the type and the documentation", async () => {
  const document = await open("hover.nwa", SHAPES);
  await messages(document, "no messages", (found) => found.length === 0);
  const hover = async (piece: string): Promise<string> => {
    const hovers = await vscode.commands.executeCommand<vscode.Hover[]>(
      "vscode.executeHoverProvider",
      document.uri,
      place(document, piece),
    );
    const parts = hovers.flatMap((hover) => hover.contents);
    return parts.map((part) => (typeof part === "string" ? part : part.value)).join("\n");
  };
  assert.equal(await hover("let pl|ot"), "```nawia\nlet plot: Plot\n```");
  assert.equal(
    await hover("plot.pr|ice(2.5)"),
    "```nawia\nfn price(plot: Plot, each: Float) -> Float\n```\n\n---\n\nHow much a plot costs.",
  );
  assert.match(await hover("pri|nt(plot.name)"), /Writes a value and a newline/);
  assert.equal(await hover("fn ma|in"), "```nawia\nfn main()\n```");
  assert.equal(await hover("|fn main"), "");
});

test("go to definition", async () => {
  const document = await open("definition.nwa", SHAPES);
  await messages(document, "no messages", (found) => found.length === 0);
  const definition = async (piece: string): Promise<string[]> => {
    const found = await vscode.commands.executeCommand<(vscode.Location | vscode.LocationLink)[]>(
      "vscode.executeDefinitionProvider",
      document.uri,
      place(document, piece),
    );
    return found.map((one) => {
      const range = "targetUri" in one ? (one.targetSelectionRange ?? one.targetRange) : one.range;
      return `${range.start.line + 1}:${document.getText(range)}`;
    });
  };
  assert.deepEqual(await definition("plot.pr|ice(2.5)"), ["4:price"]);
  assert.deepEqual(await definition("print(pl|ot.name)"), ["17:plot"]);
  assert.deepEqual(await definition("print(plot.na|me)"), ["1:name"]);
  assert.deepEqual(await definition("= Pl|ot {"), ["1:Plot"]);
  assert.deepEqual(await definition("pri|nt(plot.name)"), []);
});

test("after a dot: fields, then methods, then the functions that fit", async () => {
  const document = await open("complete.nwa", SHAPES.replace("print(plot.name)", "plot."));
  const at = place(document, "plot.|\n");
  const list = await until<vscode.CompletionList>("the completions", async () => {
    const list = await vscode.commands.executeCommand<vscode.CompletionList>(
      "vscode.executeCompletionItemProvider",
      document.uri,
      at,
      ".",
    );
    return list.items.length > 0 && list;
  });
  const items = [...list.items].sort((a, b) => (a.sortText ?? "").localeCompare(b.sortText ?? ""));
  const label = (item: vscode.CompletionItem): string =>
    typeof item.label === "string" ? item.label : item.label.label;
  assert.deepEqual(items.map(label), ["name", "area", "to_string", "name(plot, ...)", "price"]);
  assert.deepEqual(
    items.map((item) => item.kind),
    [
      vscode.CompletionItemKind.Field,
      vscode.CompletionItemKind.Field,
      vscode.CompletionItemKind.Method,
      vscode.CompletionItemKind.Function,
      vscode.CompletionItemKind.Function,
    ],
  );
  // `double` takes an Int, so it is not offered on a Plot.
  assert.ok(!items.map(label).includes("double"));

  // Choosing a function writes a dot call without its first parameter.
  const price = items[4];
  assert.ok(price.insertText instanceof vscode.SnippetString);
  assert.equal(price.insertText.value, "price($0)");
  assert.equal(price.detail, "fn price(plot: Plot, each: Float) -> Float");

  // A field has the same name as `name`, so the function is written the
  // other way around, and the value with its dot goes away.
  const name = items[3];
  assert.ok(name.insertText instanceof vscode.SnippetString);
  assert.equal(name.insertText.value, "name(plot, $0)");
  const before = name.additionalTextEdits ?? [];
  assert.deepEqual(before.map((edit) => [document.getText(edit.range), edit.newText]), [["plot.", ""]]);
});

test("saving a file tidies it up", async () => {
  const tidy = "fn main() {\n  let numbers = [1, 2, 3]\n  print(numbers)\n}\n";
  const messy = 'fn main(){\n      let numbers=[1,2,3]\n\n\n  print( numbers )\n}';
  const document = await open("format.nwa", tidy);
  await messages(document, "no messages", (found) => found.length === 0);
  await replaceAll(document, messy);
  // First the formatter alone, so that a failure says which half it is.
  const edits = await vscode.commands.executeCommand<vscode.TextEdit[] | undefined>(
    "vscode.executeFormatDocumentProvider",
    document.uri,
    { tabSize: 2, insertSpaces: true },
  );
  assert.ok(edits !== undefined && edits.length > 0, "the formatter has something to change");
  // Then a save. Right after a file opens, VS Code sometimes saves it
  // without asking the formatter, on Linux and macOS in CI. A person is
  // never that fast, so the test saves again, and says how often.
  const opened = Date.now();
  let saves = 0;
  await until<boolean>("a save that tidies", async () => {
    if (saves > 0) {
      await new Promise((resolve) => setTimeout(resolve, 200));
      await replaceAll(document, messy);
    }
    saves += 1;
    assert.ok(await document.save());
    if (document.getText() === tidy.replace("3]\n", "3]\n\n")) return true;
    if (saves === 1) {
      await vscode.commands.executeCommand("editor.action.formatDocument");
      console.log(`        (the command Format Document gave ${JSON.stringify(document.getText())})`);
    }
    return false;
  });
  console.log(`        (tidy after ${saves} saves, ${Date.now() - opened} ms)`);
  assert.ok(!document.isDirty);

  // A file with a syntax mistake is saved as it is.
  const broken = "fn main( {\n      print(1)\n}\n";
  await replaceAll(document, broken);
  assert.ok(await document.save());
  assert.equal(document.getText(), broken);
});

test("the outline lists what a file declares", async () => {
  const document = await open("outline.nwa", SHAPES);
  const found = await until<vscode.DocumentSymbol[]>("the outline", async () => {
    const found = await vscode.commands.executeCommand<vscode.DocumentSymbol[] | undefined>(
      "vscode.executeDocumentSymbolProvider",
      document.uri,
    );
    return found !== undefined && found.length > 0 && found;
  });
  assert.deepEqual(found.map((symbol) => symbol.name), ["Plot", "price", "name", "double", "main"]);
  assert.deepEqual(found[0].children.map((child) => child.name), ["name", "area"]);
});

test("without nawia there is a clear message, and it comes back", async () => {
  const shown: string[] = [];
  const window = vscode.window as { showErrorMessage: unknown };
  const real = window.showErrorMessage;
  window.showErrorMessage = (message: string) => {
    shown.push(message);
    return Promise.resolve(undefined);
  };
  const settings = vscode.workspace.getConfiguration("nawia");
  const path = settings.get<string>("path");
  const extension = await api();
  try {
    const nowhere = vscode.Uri.joinPath(folder(), "nowhere", "nawia").fsPath;
    await settings.update("path", nowhere, vscode.ConfigurationTarget.Workspace);
    const missing = await until<Status>("the server to stop", async () => {
      const status = await extension.status();
      return status.kind !== "running" && status;
    });
    assert.equal(missing.kind, "missing");
    const message =
      `The setting \`nawia.path\` points to ${nowhere}, but Nawia is not there. ` +
      "Colours still work. Messages, fixes and completions need it.";
    assert.equal(missing.message, message);
    // An installed extension has a `vscode.window` of its own, so the
    // tests can only see what it shows while they are a part of it.
    if (!process.env.VSIX) assert.deepEqual(shown, [message]);
    // The file keeps its language, and the editor keeps working.
    const document = await open("alone.nwa", SCORES);
    assert.equal(document.languageId, "nawia");
  } finally {
    window.showErrorMessage = real;
    await settings.update("path", path, vscode.ConfigurationTarget.Workspace);
  }
  await until<Status>("the server to start", async () => {
    const status = await extension.status();
    return status.kind === "running" && status;
  });
  const document = await open("back.nwa", SCORES);
  await messages(document, "the message", (found) => found.length === 1);
});
