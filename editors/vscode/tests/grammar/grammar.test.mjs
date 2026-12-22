// Tests of the colours: the grammar reads every example, and a file of hard
// cases, with the same engine that VS Code uses. What it finds is compared
// with the snapshots next to this file.
//
// To accept new snapshots: UPDATE_SNAPSHOTS=1 npm run test:grammar

import assert from "node:assert/strict";
import { mkdirSync, readFileSync, readdirSync, writeFileSync, existsSync } from "node:fs";
import { createRequire } from "node:module";
import { basename, dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import oniguruma from "vscode-oniguruma";
import textmate from "vscode-textmate";

const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..", "..");
const examples = join(extension, "..", "..", "examples");
const snapshots = join(here, "snapshots");

async function loadGrammar() {
  const require = createRequire(import.meta.url);
  const wasm = readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm"));
  await oniguruma.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
  const registry = new textmate.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: (patterns) => new oniguruma.OnigScanner(patterns),
      createOnigString: (text) => new oniguruma.OnigString(text),
    }),
    loadGrammar: async (scope) => {
      assert.equal(scope, "source.nawia");
      const path = join(extension, "syntaxes", "nawia.tmLanguage.json");
      return textmate.parseRawGrammar(readFileSync(path, "utf8"), path);
    },
  });
  return registry.loadGrammar("source.nawia");
}

const grammar = await loadGrammar();

/// The pieces of every line, each with its scopes. `source.nawia` is on all
/// of them, so it is left out.
function tokens(text) {
  const lines = [];
  let stack = textmate.INITIAL;
  for (const line of text.split("\n")) {
    const result = grammar.tokenizeLine(line, stack);
    stack = result.ruleStack;
    lines.push({
      line,
      // A string never goes on to the next line, and neither does anything
      // else but a `/* */` comment.
      open: stack.depth,
      tokens: result.tokens.map((token) => ({
        text: line.slice(token.startIndex, token.endIndex),
        start: token.startIndex,
        scopes: token.scopes.filter((scope) => scope !== "source.nawia"),
      })),
    });
  }
  return lines;
}

/// A snapshot that a person can read: each line of the code, and under it
/// the pieces that got a colour. The examples are long, so theirs leave out
/// brackets, commas and the like. The hard cases show everything.
function show(text, everything) {
  let out = "";
  for (const { line, tokens: found } of tokens(text)) {
    out += `>${line}\n`;
    for (const token of found) {
      if (token.text.trim() === "" || token.scopes.length === 0) continue;
      const last = token.scopes[token.scopes.length - 1];
      if (!everything && last.startsWith("punctuation.")) continue;
      const short = token.scopes.map((scope) => scope.replace(/\.nawia$/, "")).join("  ");
      out += `#${" ".repeat(token.start)}${"^".repeat(token.text.length)} ${short}\n`;
    }
  }
  return out;
}

function compare(name, text, everything = false) {
  const path = join(snapshots, `${name}.snap`);
  const found = show(text, everything);
  if (process.env.UPDATE_SNAPSHOTS || !existsSync(path)) {
    mkdirSync(snapshots, { recursive: true });
    writeFileSync(path, found);
    return;
  }
  const expected = readFileSync(path, "utf8").replaceAll("\r\n", "\n");
  assert.equal(found, expected, `the colours of ${name} changed`);
}

function read(path) {
  return readFileSync(path, "utf8").replaceAll("\r\n", "\n");
}

const programs = readdirSync(examples).filter((name) => name.endsWith(".nwa")).sort();

test("there are examples to read", () => {
  assert.ok(programs.length >= 6);
});

for (const name of programs) {
  test(`the colours of ${name}`, () => {
    compare(basename(name, ".nwa"), read(join(examples, name)));
  });
}

test("the colours of the hard cases", () => {
  compare("cases", read(join(here, "cases.nwa")), true);
});

test("every piece of an example has a colour", () => {
  for (const name of programs) {
    for (const { line, tokens: found } of tokens(read(join(examples, name)))) {
      for (const token of found) {
        if (token.text.trim() === "") continue;
        assert.ok(token.scopes.length > 0, `${name}: \`${token.text}\` in \`${line}\` has no scope`);
      }
    }
  }
});

test("nothing but a block comment goes on to the next line", () => {
  for (const path of [...programs.map((name) => join(examples, name)), join(here, "cases.nwa")]) {
    for (const { line, open, tokens: found } of tokens(read(path))) {
      const last = found[found.length - 1];
      const inComment = last !== undefined && last.scopes.includes("comment.block.nawia");
      assert.ok(open === 1 || inComment, `${path}: something is still open after \`${line}\``);
    }
  }
});

// What a piece of code is, for the test below.
function scopesOf(line, piece) {
  const found = tokens(line)[0].tokens.filter((token) => token.text === piece);
  assert.ok(found.length > 0, `\`${piece}\` is not one piece of \`${line}\``);
  return found[0].scopes.join(" ");
}

test("keywords, as the lexer knows them", () => {
  // The list in `TokenKind::keyword` of crates/syntax/src/token.rs.
  const tokenSource = read(join(extension, "..", "..", "crates", "syntax", "src", "token.rs"));
  const list = tokenSource.slice(tokenSource.indexOf("fn keyword("));
  const keywords = [...list.slice(0, list.indexOf("_ => return None")).matchAll(/"([a-z]+)" =>/g)].map((match) => match[1]);
  assert.ok(keywords.length >= 16, "the list of the lexer was found");
  for (const keyword of keywords) {
    const scopes = scopesOf(`${keyword} `, keyword);
    assert.match(scopes, /^(keyword\.control|storage\.type|constant\.language)/, keyword);
    // And a name that only starts like one is a name.
    assert.match(scopesOf(`${keyword}_x `, `${keyword}_x`), /^variable\.other/, keyword);
  }
});
