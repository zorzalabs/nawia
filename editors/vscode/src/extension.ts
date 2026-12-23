// The Nawia extension for VS Code.
//
// The colours come from the grammar in `syntaxes`, and need no code. All the
// rest (messages while you type, fixes, hover, completions, the formatter)
// comes from `nawia lsp`, the language server that is part of the `nawia`
// program. This file finds that program, starts it, and says so in plain
// words if it isn't there.

import { execFile } from "node:child_process";
import { homedir } from "node:os";
import { join } from "node:path";

import * as vscode from "vscode";
import {
  LanguageClient,
  RevealOutputChannelOn,
  type LanguageClientOptions,
  type ServerOptions,
} from "vscode-languageclient/node";

const INSTALL = "https://github.com/zorzalabs/nawia#install";

/// What became of the last try to start the server.
export type Status =
  | { kind: "running"; command: string; version: string }
  | { kind: "missing" | "old" | "failed"; message: string };

/// What `activate` gives back. The tests use it to wait for the server.
export interface Api {
  status(): Promise<Status>;
}

let client: LanguageClient | undefined;
let output: vscode.LogOutputChannel;
let item: vscode.LanguageStatusItem;
// Each start waits for the one before it, so two of them never overlap.
let latest: Promise<Status>;

export function activate(context: vscode.ExtensionContext): Api {
  output = vscode.window.createOutputChannel("Nawia", { log: true });
  item = vscode.languages.createLanguageStatusItem("nawia.server", { language: "nawia" });
  item.name = "Nawia";
  latest = startAgain();
  context.subscriptions.push(
    output,
    item,
    vscode.commands.registerCommand("nawia.restartServer", restart),
    vscode.commands.registerCommand("nawia.howToInstall", () =>
      vscode.env.openExternal(vscode.Uri.parse(INSTALL)),
    ),
    vscode.workspace.onDidChangeConfiguration((change) => {
      if (change.affectsConfiguration("nawia.path")) restart();
    }),
    // Only a trusted folder may say where `nawia` is.
    vscode.workspace.onDidGrantWorkspaceTrust(restart),
  );
  return { status: () => latest };
}

export function deactivate(): Promise<void> {
  return stop();
}

function restart(): Promise<Status> {
  latest = latest.then(startAgain, startAgain);
  return latest;
}

async function startAgain(): Promise<Status> {
  await stop();
  const status = await start();
  show(status);
  return status;
}

async function stop(): Promise<void> {
  const old = client;
  client = undefined;
  try {
    await old?.stop();
  } catch {
    // It was not running, which is all we wanted.
  }
}

async function start(): Promise<Status> {
  const found = await find();
  if (found.kind !== "running") return found;
  const serverOptions: ServerOptions = { command: found.command, args: ["lsp"] };
  const clientOptions: LanguageClientOptions = {
    // Every Nawia text, saved or not: the server reads no files.
    documentSelector: [{ language: "nawia" }],
    outputChannel: output,
    revealOutputChannelOn: RevealOutputChannelOn.Never,
  };
  client = new LanguageClient("nawia", "Nawia", serverOptions, clientOptions);
  try {
    await client.start();
  } catch (error) {
    client = undefined;
    const words = error instanceof Error ? error.message : String(error);
    return { kind: "failed", message: `Nawia could not start: ${words}` };
  }
  return found;
}

/// Looks for a `nawia` that can serve an editor.
async function find(): Promise<Status> {
  const setting = vscode.workspace.getConfiguration("nawia").get<string>("path", "").trim();
  const candidates = setting !== "" ? [home(setting)] : ["nawia", ...usualPlaces()];
  for (const command of candidates) {
    const version = /^nawia (\S+)/.exec((await ask(command, ["--version"])) ?? "")?.[1];
    if (version === undefined) continue;
    // The first versions had no `lsp` command. The help text lists it.
    const help = (await ask(command, ["--help"])) ?? "";
    if (!/^\s*nawia lsp\s*$/m.test(help)) {
      const message =
        `Nawia ${version} is too old to work with the editor. ` +
        "Messages, fixes and completions start once a newer one is installed.";
      return { kind: "old", message };
    }
    return { kind: "running", command, version };
  }
  if (setting !== "") {
    const message =
      `The setting \`nawia.path\` points to ${setting}, but Nawia is not there. ` +
      "Colours still work. Messages, fixes and completions need it.";
    return { kind: "missing", message };
  }
  const message =
    "Nawia is not installed, or the editor can't find it. " +
    "Colours still work. Messages, fixes and completions need it.";
  return { kind: "missing", message };
}

/// Where the install scripts and `cargo install` put `nawia`. An editor that
/// was started from the Dock or the Start menu, or before `nawia` was
/// installed, doesn't always know these folders.
function usualPlaces(): string[] {
  if (process.platform === "win32") {
    const programs = join(process.env.LOCALAPPDATA ?? join(homedir(), "AppData", "Local"), "Programs");
    return [join(programs, "nawia", "nawia.exe"), join(homedir(), ".cargo", "bin", "nawia.exe")];
  }
  return [join(homedir(), ".local", "bin", "nawia"), join(homedir(), ".cargo", "bin", "nawia")];
}

function home(path: string): string {
  return path.startsWith("~/") ? join(homedir(), path.slice(2)) : path;
}

/// Runs a program and gives back what it wrote, if it worked.
function ask(command: string, args: string[]): Promise<string | undefined> {
  return new Promise((resolve) => {
    const options = { timeout: 10_000, windowsHide: true };
    execFile(command, args, options, (error, stdout) => resolve(error ? undefined : stdout));
  });
}

/// Says how it went: quietly in the status of the language, and with a
/// message if something is in the way.
function show(status: Status): void {
  if (status.kind === "running") {
    item.severity = vscode.LanguageStatusSeverity.Information;
    item.text = `Nawia ${status.version}`;
    item.detail = status.command;
    item.command = { command: "nawia.restartServer", title: "Restart" };
    output.info(`Started ${status.command} lsp (Nawia ${status.version}).`);
    return;
  }
  item.severity = vscode.LanguageStatusSeverity.Error;
  item.text = status.kind === "missing" ? "Nawia is not installed" : "Nawia is not running";
  item.detail = status.message;
  item.command = { command: "nawia.howToInstall", title: "How to install" };
  output.error(status.message);
  const install = "How to Install";
  const setting = "Set the Path";
  void vscode.window.showErrorMessage(status.message, install, setting).then((choice) => {
    if (choice === install) {
      void vscode.commands.executeCommand("nawia.howToInstall");
    } else if (choice === setting) {
      void vscode.commands.executeCommand("workbench.action.openSettings", "nawia.path");
    }
  });
}
