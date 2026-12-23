import { expect, type Page } from "@playwright/test";
import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

export const root = fileURLToPath(new URL("../..", import.meta.url));

/// The part of a share link after `#`, made as the page makes it.
export async function link(code: string): Promise<string> {
  const stream = new Blob([code]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  const bytes = new Uint8Array(await new Response(stream).arrayBuffer());
  return "code=" + Buffer.from(bytes).toString("base64url");
}

/// Opens the playground with this code in it.
export async function open(page: Page, code: string, query = "") {
  await page.goto(`./${query}#${await link(code)}`);
  await ready(page);
}

export async function ready(page: Page) {
  await expect(page.locator("body")).toHaveAttribute("data-ready", "true");
}

/// Runs the code, waits until it ends, and gives back what the output panel
/// shows: the output, and the errors apart.
export async function run(page: Page, timeout = 30_000) {
  await page.locator("#run").click();
  await expect(page.locator("#run")).toBeEnabled({ timeout });
  return output(page);
}

export async function output(page: Page) {
  return page.locator("#output").evaluate((element) => {
    let stdout = "";
    let stderr = "";
    for (const node of element.childNodes) {
      if (node instanceof Text) stdout += node.data;
      else if (node instanceof HTMLElement && node.classList.contains("stderr")) {
        stderr += node.textContent;
      }
    }
    return { stdout, stderr, status: document.querySelector("#status")!.textContent! };
  });
}

/// The code in the editor.
export async function code(page: Page): Promise<string> {
  return page.locator(".cm-content").evaluate((element) => {
    // The editor's view, found as `EditorView.findFromDOM` finds it. The
    // page itself has no hook for tests.
    type View = { state: { doc: { toString(): string } } };
    const tile = (element as unknown as { cmTile: { root: { view: View } } }).cmTile;
    return tile.root.view.state.doc.toString();
  });
}

/// The programs in `examples/`, with the output that `nawia run` gives.
export function examples(): { name: string; source: string; out: string }[] {
  const folder = `${root}/examples`;
  return readdirSync(folder)
    .filter((file) => file.endsWith(".nwa"))
    .map((file) => {
      const name = file.replace(/\.nwa$/, "");
      return {
        name,
        source: readFileSync(`${folder}/${file}`, "utf8"),
        out: readFileSync(`${folder}/${name}.out`, "utf8"),
      };
    });
}

/// The programs whose output and errors from the CLI are kept next to them.
export function programs(): { name: string; source: string; stdout: string; stderr: string }[] {
  const folder = `${root}/playground/tests/programs`;
  return readdirSync(folder)
    .filter((file) => file.endsWith(".nwa"))
    .map((file) => {
      const name = file.replace(/\.nwa$/, "");
      const read = (extension: string) => readFileSync(`${folder}/${name}.${extension}`, "utf8");
      return { name, source: read("nwa"), stdout: read("stdout"), stderr: read("stderr") };
    });
}

/// What the lessons of the tour print, and what their mistakes do. A test of
/// the CLI writes these files.
export function lesson(name: string) {
  const read = (file: string) => readFileSync(`${root}/playground/${file}`, "utf8");
  return {
    code: read(`src/tour/${name}.nwa`),
    mistake: read(`src/tour/${name}.mistake.nwa`),
    stdout: read(`tests/tour/${name}.stdout`),
    stderr: read(`tests/tour/${name}.mistake.stderr`),
  };
}

export const lessonNames = readdirSync(`${root}/playground/src/tour`)
  .filter((file) => file.endsWith(".nwa") && !file.endsWith(".mistake.nwa"))
  .map((file) => file.replace(/\.nwa$/, ""));
