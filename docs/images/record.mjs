// Makes the GIFs of the README. It drives the built playground, and the VS
// Code that the tests of the extension downloaded, and takes a picture after
// each step. ffmpeg puts them together, each with its own time. That gives
// smaller and sharper files than a recorded video.
//
// Before: build the playground (`npm run wasm && npm run build`), and run the
// tests of the extension once, which download VS Code. Needs ffmpeg.
//
//   node docs/images/record.mjs [playground] [fix] [vscode]

import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, realpathSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { _electron, chromium } from "../../playground/node_modules/@playwright/test/index.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const wanted = process.argv.slice(2);
const work = realpathSync(mkdtempSync(join(tmpdir(), "nawia-gif-")));

/// A row of pictures, and how long each one stays, in seconds.
class Film {
  frames = [];
  mouse = { x: 0, y: 0 };

  /// `clip` is the part of the page to show. All of it by default.
  constructor(page, name, clip) {
    this.page = page;
    this.clip = clip;
    this.name = name;
    this.folder = join(work, name);
    mkdirSync(this.folder);
  }

  async shot(seconds) {
    const file = join(this.folder, `${String(this.frames.length).padStart(3, "0")}.png`);
    await this.page.screenshot({ path: file, scale: "device", clip: this.clip });
    this.frames.push(`file '${file}'\nduration ${seconds}`);
  }

  async type(text, seconds = 0.07) {
    for (const letter of text) {
      await this.page.keyboard.type(letter);
      await this.shot(seconds);
    }
  }

  /// The browser takes pictures without the mouse, so the page gets its own.
  async pointer(x, y) {
    this.mouse = { x, y };
    await this.page.evaluate(
      ([x, y]) => {
        let arrow = document.getElementById("film-mouse");
        if (!arrow) {
          arrow = document.createElement("div");
          arrow.id = "film-mouse";
          arrow.style.cssText = "position:fixed;z-index:99999;width:20px;height:24px;pointer-events:none";
          const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
          svg.setAttribute("viewBox", "0 0 20 24");
          const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
          path.setAttribute("d", "M2 1v18l4.6-4.3 3 7 3-1.3-3-6.8H16z");
          path.setAttribute("fill", "#111");
          path.setAttribute("stroke", "#fff");
          path.setAttribute("stroke-width", "1.4");
          svg.append(path);
          arrow.append(svg);
          document.body.append(arrow);
        }
        arrow.style.left = `${x}px`;
        arrow.style.top = `${y}px`;
      },
      [x, y],
    );
  }

  async click(locator) {
    const box = await locator.boundingBox();
    const to = { x: box.x + box.width * 0.6, y: box.y + box.height * 0.6 };
    const from = this.mouse;
    const steps = 7;
    for (let step = 1; step <= steps; step++) {
      const part = step / steps;
      const eased = part * part * (3 - 2 * part);
      await this.pointer(from.x + (to.x - from.x) * eased, from.y + (to.y - from.y) * eased);
      await this.shot(0.05);
    }
    await this.shot(0.35);
    await locator.click();
  }

  save(width) {
    const list = join(this.folder, "list.txt");
    // ffmpeg forgets the time of the last picture unless it comes twice.
    const last = this.frames.at(-1).split("\n")[0];
    writeFileSync(list, `${this.frames.join("\n")}\n${last}\n`);
    const out = join(here, `${this.name}.gif`);
    const filter =
      `scale=${width}:-1:flags=lanczos,split[a][b];` +
      "[a]palettegen=max_colors=96:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle";
    execFileSync("ffmpeg", [
      "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", list,
      "-vf", filter, "-fps_mode", "vfr", "-loop", "0", out,
    ]);
    console.log(`${this.name}.gif: ${this.frames.length} pictures, ${Math.round(statSync(out).size / 1024)} KB`);
  }
}

async function link(code) {
  const stream = new Blob([code]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  return "code=" + Buffer.from(await new Response(stream).arrayBuffer()).toString("base64url");
}

/// Opens the playground with a program, and the cursor behind `marker`.
async function playground(browser, name, code, line, height) {
  const page = await browser.newPage({
    viewport: { width: 1040, height },
    deviceScaleFactor: 1.5,
    colorScheme: "light",
  });
  // The page checks the code a quarter of a second after the last key. A
  // picture takes about as long as that, so messages about half a word would
  // come and go. People type faster.
  await page.addInitScript(() => {
    const real = window.setTimeout;
    window.setTimeout = (run, wait, ...rest) => real(run, wait === 250 ? 1000 : wait, ...rest);
  });
  await page.goto(`http://localhost:4173/#${await link(code)}`);
  await page.locator("body[data-ready=true]").waitFor();
  // A blinking cursor would be there in some pictures and not in others.
  await page.addStyleTag({ content: ".cm-cursorLayer{animation:none !important}" });
  await page.locator(".cm-line").nth(line).click();
  await page.keyboard.press("End");
  const film = new Film(page, name);
  await film.pointer(520, 330);
  return film;
}

async function recordPlayground(browser) {
  const code = `struct Planet { name: String, moons: Int }

fn main() {
  let planets = [
    Planet { name: "Saturn", moons: 274 },
    Planet { name: "Mars", moons: 2 },
    Planet { name: "Jupiter", moons: 97 },
  ]
  print("{planets.length()} planets")
  
}
`;
  const film = await playground(browser, "playground", code, 9, 420);
  const { page } = film;
  await film.shot(0.8);
  // The editor closes quotes and brackets by itself, as it does for people.
  await film.type("for planet in planets {");
  await page.keyboard.press("Enter");
  await film.type('print("{planet.name}: {planet.moons} moons');
  await page.waitForTimeout(1300);
  await film.shot(0.6);
  await film.click(page.locator("#run"));
  await page.locator("#status", { hasText: "Finished" }).waitFor();
  await film.shot(3.5);
  film.save(1248);
}

async function recordFix(browser) {
  const code = `fn main() {
  let scores = [12, 7, 30]
  print(scores.sorted())
  
}
`;
  const film = await playground(browser, "fix", code, 3, 620);
  const { page } = film;
  await film.shot(0.8);
  await film.type("print(scores.lenght(");
  // Out of the brackets that the editor closed.
  await page.keyboard.press("End");
  await page.locator("#messages", { hasText: "did you mean" }).waitFor();
  await film.shot(3.2);
  await film.click(page.locator("#messages .fix"));
  await page.locator("#summary", { hasText: "No mistakes" }).waitFor();
  await film.shot(1.2);
  await film.click(page.locator("#run"));
  await page.locator("#status", { hasText: "Finished" }).waitFor();
  await film.shot(2.8);
  film.save(1248);
}

/// The quick fix in VS Code, in a profile and a folder of its own.
async function recordEditor() {
  const downloads = join(root, "editors/vscode/.vscode-test");
  const newest = readdirSync(downloads)
    .filter((name) => name.startsWith("vscode-"))
    .sort((a, b) => a.localeCompare(b, "en", { numeric: true }))
    .at(-1);
  const app = join(downloads, newest, "Visual Studio Code.app/Contents/MacOS");
  const folder = join(work, "work");
  mkdirSync(join(folder, ".vscode"), { recursive: true });
  const file = join(folder, "scores.nwa");
  writeFileSync(file, "fn main() {\n  let scores = [12, 7, 30]\n  print(scores.sorted())\n  \n}\n");
  const settings = join(work, "profile/User");
  mkdirSync(settings, { recursive: true });
  writeFileSync(
    join(settings, "settings.json"),
    JSON.stringify({
      "nawia.path": join(root, "target/release/nawia"),
      "workbench.startupEditor": "none",
      "workbench.colorTheme": "Default Dark Modern",
      "workbench.activityBar.location": "hidden",
      "workbench.secondarySideBar.defaultVisibility": "hidden",
      "workbench.statusBar.visible": false,
      "workbench.layoutControl.enabled": false,
      "window.commandCenter": false,
      "chat.disableAIFeatures": true,
      "editor.minimap.enabled": false,
      "editor.fontSize": 16,
      "editor.cursorBlinking": "solid",
      "editor.lightbulb.enabled": "off",
      "editor.quickSuggestions": { other: "off" },
      "editor.suggestOnTriggerCharacters": false,
      "editor.parameterHints.enabled": false,
      "editor.occurrencesHighlight": "off",
      "breadcrumbs.enabled": false,
      "telemetry.telemetryLevel": "off",
      "update.mode": "none",
      "security.workspace.trust.enabled": false,
    }),
  );
  const editor = await _electron.launch({
    executablePath: join(app, readdirSync(app)[0]),
    args: [
      folder, file,
      `--extensionDevelopmentPath=${join(root, "editors/vscode")}`,
      `--user-data-dir=${join(work, "profile")}`,
      `--extensions-dir=${join(work, "extensions")}`,
      "--skip-welcome", "--skip-release-notes", "--force-device-scale-factor=1.5",
    ],
  });
  try {
    const page = await editor.firstWindow();
    await editor.evaluate(({ BrowserWindow }) => {
      const [window] = BrowserWindow.getAllWindows();
      window.setSize(900, 330);
    });
    await page.locator(".monaco-editor .view-lines").waitFor({ timeout: 60_000 });
    const mod = process.platform === "darwin" ? "Meta" : "Control";
    await page.locator(".view-line").nth(3).click();
    await page.keyboard.press(`${mod}+b`);
    await page.keyboard.press("End");
    // The server is ready once the first mistake gets its mark.
    await page.keyboard.type("x");
    await page.locator(".squiggly-error").first().waitFor({ timeout: 60_000 });
    await page.keyboard.press("Backspace");
    await page.locator(".squiggly-error").first().waitFor({ state: "detached" });
    await page.waitForTimeout(1500);
    // Without the title bar, which says that this is a VS Code for tests.
    const film = new Film(page, "vscode", { x: 0, y: 32, width: 900, height: 298 });
    await film.shot(0.8);
    await film.type("print(scores.lenght())");
    await page.locator(".squiggly-error").first().waitFor();
    // Back into the word, and the message as VS Code shows it.
    for (let step = 0; step < 5; step++) await page.keyboard.press("ArrowLeft");
    await film.shot(0.8);
    await page.keyboard.press(`${mod}+k`);
    await page.keyboard.press(`${mod}+i`);
    await page.locator(".monaco-hover-content", { hasText: "did you mean" }).first().waitFor();
    await page.waitForTimeout(400);
    await film.shot(3);
    await page.keyboard.press("Escape");
    await page.keyboard.press(`${mod}+.`);
    await page.locator(".action-widget").first().waitFor();
    await page.waitForTimeout(400);
    await film.shot(1.8);
    await page.keyboard.press("Enter");
    await page.locator(".squiggly-error").first().waitFor({ state: "detached" });
    await page.waitForTimeout(300);
    await film.shot(2.5);
    film.save(1100);
  } finally {
    await editor.close();
  }
}

const asked = (name) => wanted.length === 0 || wanted.includes(name);
try {
  if (asked("playground") || asked("fix")) {
    const server = spawn("npm", ["run", "preview"], { cwd: join(root, "playground"), stdio: "ignore", detached: true });
    const browser = await chromium.launch();
    try {
      for (let tries = 0; tries < 50; tries++) {
        if (await fetch("http://localhost:4173/").then(() => true, () => false)) break;
        await new Promise((resolve) => setTimeout(resolve, 200));
      }
      if (asked("playground")) await recordPlayground(browser);
      if (asked("fix")) await recordFix(browser);
    } finally {
      await browser.close();
      process.kill(-server.pid);
    }
  }
  if (asked("vscode")) await recordEditor();
} finally {
  if (process.env.KEEP) console.log(work);
  else rmSync(work, { recursive: true, force: true });
}
