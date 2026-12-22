// Starts a VS Code of its own with the extension in it, and runs the tests
// of `suite.ts` there. It is downloaded once into `.vscode-test`, so this
// needs no editor on the computer and touches no settings of one.
//
//   VSCODE_VERSION  which one to download. The newest by default.
//   NAWIA           the `nawia` to test with. `target/debug/nawia` by default.
//   VSCODE_LOG      how much VS Code writes to its logs, such as `trace`. If
//                   the tests fail, the logs are kept in `out/logs`.
//   VSIX            a packaged extension. It is installed the way a person
//                   installs it, and the tests run against that, and not
//                   against the files in this folder.

import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import {
  downloadAndUnzipVSCode,
  resolveCliArgsFromVSCodeExecutablePath,
  runTests,
} from "@vscode/test-electron";

const extension = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");
const name = process.platform === "win32" ? "nawia.exe" : "nawia";
const nawia = resolve(process.env.NAWIA ?? join(extension, "..", "..", "target", "debug", name));
if (!existsSync(nawia)) {
  console.error(`There is no nawia at ${nawia}.\n\nhelp: build it first with \`cargo build -p nawia\``);
  process.exit(1);
}

// A folder to work in, and a fresh profile. Both are short paths in the
// temporary folder, because macOS has a limit for the paths of sockets.
const folder = realpathSync(mkdtempSync(join(tmpdir(), "nawia-")));
const workspace = join(folder, "work");
const profile = join(folder, "profile");
mkdirSync(join(workspace, ".vscode"), { recursive: true });
const settings = { "nawia.path": nawia };
const logging = process.env.VSCODE_LOG ? ["--log", process.env.VSCODE_LOG] : [];
// With logs, what the editor and the server say to each other is in them.
if (logging.length > 0) settings["nawia.trace.server"] = "verbose";
writeFileSync(join(workspace, ".vscode", "settings.json"), JSON.stringify(settings));

/// Installs the package into a folder of its own. The tests still need an
/// extension "in development" to belong to, so they get an empty one.
function install(vscodeExecutablePath, vsix) {
  const extensions = join(folder, "extensions");
  const [cli, ...args] = resolveCliArgsFromVSCodeExecutablePath(vscodeExecutablePath);
  const installed = spawnSync(
    cli,
    [...args, "--install-extension", resolve(vsix), "--extensions-dir", extensions, "--user-data-dir", profile],
    { stdio: "inherit", shell: process.platform === "win32" },
  );
  if (installed.status !== 0) throw new Error(`could not install ${vsix}`);
  const host = join(folder, "tests");
  mkdirSync(host);
  const manifest = { name: "nawia-tests", publisher: "zorzalabs", version: "0.0.0", engines: { vscode: "*" } };
  writeFileSync(join(host, "package.json"), JSON.stringify(manifest));
  return { extensionDevelopmentPath: host, launchArgs: ["--extensions-dir", extensions] };
}

// On a CI machine nobody looks at the window, and Chromium then lets it
// sleep. VS Code starts some of its parts only when the window is idle.
// Without these switches, a save was never tidied on macOS in CI, and
// only sometimes on Linux, though the formatter itself answered.
const awake = [
  "--disable-renderer-backgrounding",
  "--disable-backgrounding-occluded-windows",
  "--disable-background-timer-throttling",
];

let code = 0;
try {
  const vscodeExecutablePath = await downloadAndUnzipVSCode(process.env.VSCODE_VERSION ?? "stable");
  const which = process.env.VSIX
    ? install(vscodeExecutablePath, process.env.VSIX)
    : { extensionDevelopmentPath: extension, launchArgs: ["--disable-extensions"] };
  await runTests({
    vscodeExecutablePath,
    extensionDevelopmentPath: which.extensionDevelopmentPath,
    extensionTestsPath: join(extension, "out", "suite.js"),
    launchArgs: [workspace, ...which.launchArgs, ...logging, ...awake, "--user-data-dir", profile],
  });
} catch (error) {
  console.error(String(error));
  code = 1;
  // What VS Code itself has to say about it.
  const logs = join(extension, "out", "logs");
  rmSync(logs, { recursive: true, force: true });
  if (existsSync(join(profile, "logs"))) cpSync(join(profile, "logs"), logs, { recursive: true });
}
try {
  rmSync(folder, { recursive: true, force: true, maxRetries: 5 });
} catch {
  // Windows sometimes still holds a file. The system cleans up later.
}
process.exit(code);
