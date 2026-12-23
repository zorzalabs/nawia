// The tour: a panel above the editor with one lesson at a time. Each lesson
// fills the editor with its program, and with a mistake if you ask for it.
// The lessons themselves are in `tour/lessons.ts`.

import { lessons, program, type Lesson } from "./tour/lessons";

const PREFIX = "tour";

/// What the tour needs from the page around it.
export interface Page {
  code(): string;
  /// Shows a program of the tour, with an empty output.
  show(code: string): void;
  /// The tour is over: show what was in the editor before.
  leave(): void;
}

/// The lesson that an address asks for: `#tour` or `#tour=maps`.
export function lessonIn(hash: string): Lesson | undefined {
  const [prefix, name] = hash.replace(/^#/, "").split("=", 2);
  if (prefix !== PREFIX) return undefined;
  return lessons.find((lesson) => lesson.name === name) ?? lessons[0];
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

export class Tour {
  private lesson: Lesson | undefined;
  private readonly panel = $("lesson");
  private readonly list = $<HTMLSelectElement>("lesson-list");
  private readonly text = $("lesson-text");
  private readonly about = $("mistake-text");
  private readonly mistake = $<HTMLButtonElement>("mistake");
  private readonly back = $<HTMLButtonElement>("lesson-back");
  private readonly next = $<HTMLButtonElement>("lesson-next");
  private readonly open = $<HTMLButtonElement>("tour");

  constructor(private readonly page: Page) {
    lessons.forEach((lesson, at) => {
      this.list.add(new Option(`${at + 1}. ${lesson.title}`, lesson.name));
    });
    this.list.addEventListener("change", () => {
      this.go(lessons.find((lesson) => lesson.name === this.list.value)!);
    });
    this.back.addEventListener("click", () => this.step(-1));
    this.next.addEventListener("click", () => this.step(1));
    this.open.addEventListener("click", () => (this.lesson ? this.end() : this.go(lessons[0])));
    $("lesson-close").addEventListener("click", () => this.end());
    this.mistake.addEventListener("click", () => {
      const { code, mistake } = program(this.lesson!);
      this.page.show(this.page.code() === code ? mistake : code);
    });
  }

  get running(): boolean {
    return this.lesson !== undefined;
  }

  /// Opens a lesson, and puts it in the address, so that the back button of
  /// the browser goes to the lesson before.
  private go(lesson: Lesson) {
    history.pushState(null, "", `#${PREFIX}=${lesson.name}`);
    this.start(lesson);
  }

  private step(by: number) {
    const at = lessons.indexOf(this.lesson!) + by;
    if (at >= lessons.length) this.end();
    else this.go(lessons[at]);
    // The next lesson starts at its top, also on a phone.
    this.panel.scrollIntoView({ block: "nearest" });
  }

  start(lesson: Lesson) {
    this.lesson = lesson;
    const at = lessons.indexOf(lesson);
    this.panel.hidden = false;
    document.body.dataset.tour = lesson.name;
    this.open.setAttribute("aria-pressed", "true");
    this.list.value = lesson.name;
    this.text.replaceChildren(...lesson.text.map(paragraph));
    this.about.replaceChildren(...words(lesson.mistake));
    this.back.disabled = at === 0;
    this.next.textContent = at === lessons.length - 1 ? "Finish" : "Next";
    this.page.show(program(lesson).code);
  }

  /// Ends the tour. `quietly` is for when something else already takes over
  /// the editor, such as an example from the list.
  end(quietly = false) {
    if (this.lesson === undefined) return;
    this.lesson = undefined;
    this.panel.hidden = true;
    delete document.body.dataset.tour;
    this.open.setAttribute("aria-pressed", "false");
    if (quietly) return;
    history.pushState(null, "", location.pathname + location.search);
    this.page.leave();
  }

  /// The code in the editor is another one now.
  changed(code: string) {
    if (this.lesson === undefined) return;
    const asItWas = code === program(this.lesson).code;
    this.mistake.textContent = asItWas ? "Make the mistake" : "Put it right";
  }
}

function paragraph(text: string): HTMLElement {
  const element = document.createElement("p");
  element.append(...words(text));
  return element;
}

/// Text with `code` in backticks, and with [links](https://...).
function words(text: string): (Node | string)[] {
  return text.split(/(`[^`]+`|\[[^\]]+\]\([^)]+\))/).map((part) => {
    if (part.startsWith("`")) {
      const code = document.createElement("code");
      code.textContent = part.slice(1, -1);
      return code;
    }
    const link = part.match(/^\[([^\]]+)\]\(([^)]+)\)$/);
    if (link) {
      const a = document.createElement("a");
      [, a.textContent, a.href] = link as unknown as [string, string, string];
      return a;
    }
    return part;
  });
}
