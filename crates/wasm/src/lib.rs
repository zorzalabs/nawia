//! The compiler for the playground: checks, formats, compiles and runs Nawia
//! programs in a browser.
//!
//! Messages leave as JSON. The browser's editor counts in UTF-16 units and
//! not in bytes, so every place in them is counted that way. Each message
//! also comes rendered, the same text that the command line prints, so that
//! the page shows every line of it: the marks below the code, the
//! explanation and the `help:` lines.

mod json;
mod offsets;

use std::ops::ControlFlow;

use nawia_codegen::{Options, compile_with};
use nawia_diagnostics::{Color, Diagnostic, Severity, SourceFile, render, render_narrow};
use nawia_interp::{Ending, Host, panics};
use nawia_types::Checked;
use wasm_bindgen::prelude::wasm_bindgen;

use json::Json;
use offsets::Offsets;

/// The name of the program in messages. The page has one file.
pub const FILE_NAME: &str = "main.nwa";

/// The terminal shows the first few other places of a message. An editor can
/// show more, but thousands would make the page slow.
const MAX_OTHERS: usize = 100;

/// How wide the text of a message is on a phone: about what fits next to
/// the indent in 360 pixels.
const NARROW: usize = 40;

fn check(source: &str) -> Checked {
    let parsed = nawia_syntax::parse(source);
    nawia_types::check(source, &parsed, nawia_types::Options::default())
}

/// Everything that is wrong with a program, as a JSON array of messages.
#[wasm_bindgen(js_name = check)]
pub fn check_json(source: &str) -> String {
    let file = SourceFile::new(FILE_NAME, source);
    messages(&file, &check(source).diagnostics)
}

/// The program in the one style of Nawia. `None` if it has mistakes, because
/// a formatter that guesses could lose code.
#[wasm_bindgen]
pub fn format(source: &str) -> Option<String> {
    nawia_syntax::format(source).ok()
}

/// A program that was checked and, if it has no errors, compiled.
#[wasm_bindgen]
pub struct Build {
    messages: String,
    module: Option<Vec<u8>>,
    too_deep: String,
}

#[wasm_bindgen]
impl Build {
    /// What is wrong, as `check` says it. Warnings don't stop the build.
    #[wasm_bindgen(getter)]
    pub fn messages(&self) -> String {
        self.messages.clone()
    }

    /// The WebAssembly module, if there are no errors.
    #[wasm_bindgen(getter)]
    pub fn module(&self) -> Option<Vec<u8>> {
        self.module.clone()
    }

    /// What to say if the program nests its calls too deeply, as a JSON
    /// object. `main` is the message for the function `main`, and
    /// `functions` has one for each function of the program, by its number
    /// in the module. A module doesn't count its calls: the browser stops it
    /// when its stack is full, and the page turns that into the message.
    #[wasm_bindgen(getter, js_name = tooDeep)]
    pub fn too_deep(&self) -> String {
        self.too_deep.clone()
    }
}

/// Checks a program and compiles it.
#[wasm_bindgen]
pub fn build(source: &str) -> Build {
    let file = SourceFile::new(FILE_NAME, source);
    let checked = check(source);
    let messages = messages(&file, &checked.diagnostics);
    let Some(program) = checked.program else {
        return Build {
            messages,
            module: None,
            too_deep: "{}".to_string(),
        };
    };
    let compiled = compile_with(&program, &file, Options::default());
    let render_too_deep = |span| render(&file, &panics::too_deep_in(span), Color::Off);
    let mut functions: Vec<(u32, String)> = (compiled.functions())
        .map(|(index, span)| (index, render_too_deep(span)))
        .collect();
    functions.sort();
    let mut too_deep = Json::object();
    // Every program that compiles has a `main`.
    if let Some(main) = program.main {
        too_deep.text("main", &render_too_deep(program.functions[main.0].span));
    }
    let mut by_number = Json::object();
    for (index, text) in &functions {
        by_number.text(&index.to_string(), text);
    }
    too_deep.raw("functions", &by_number.finish());
    Build {
        messages,
        module: Some(compiled.module),
        too_deep: too_deep.finish(),
    }
}

#[wasm_bindgen]
extern "C" {
    /// Writes one line of output. The worker that runs the interpreter puts
    /// this function on `globalThis`.
    #[wasm_bindgen(js_namespace = globalThis, js_name = nawiaPrint)]
    fn print_line(line: &str);
}

/// Hands the output of the interpreter to the page, one line at a time.
struct Page {
    max_depth: usize,
}

impl Host for Page {
    fn print(&mut self, line: &str) -> ControlFlow<()> {
        print_line(line);
        ControlFlow::Continue(())
    }

    fn max_depth(&self) -> usize {
        self.max_depth
    }
}

/// Runs a program with the interpreter, for browsers that can't run what the
/// compiler makes. Lines of output go to `globalThis.nawiaPrint`. The result
/// is what the command line would write to its errors when the program ends:
/// nothing, a panic, or the error that `main` returned. `max_depth` is how
/// deeply calls may be nested.
#[wasm_bindgen]
pub fn interpret(source: &str, max_depth: u32) -> String {
    let mut page = Page {
        max_depth: max_depth as usize,
    };
    run_with(source, &mut page)
}

/// [`interpret`], with any host. The tests use one that collects the lines.
pub fn run_with(source: &str, host: &mut dyn Host) -> String {
    let file = SourceFile::new(FILE_NAME, source);
    let Some(program) = check(source).program else {
        // The page checks first, so this doesn't happen.
        return String::new();
    };
    match nawia_interp::run(program, host).ending {
        Ending::Done | Ending::Closed => String::new(),
        Ending::Failed(error) => format!("error: {error}\n"),
        Ending::Panic(panic) => render(&file, &panic, Color::Off),
    }
}

/// The messages as a JSON array.
fn messages(file: &SourceFile, diagnostics: &[Diagnostic]) -> String {
    let offsets = Offsets::new(file.text());
    let items: Vec<String> = (diagnostics.iter())
        .map(|diagnostic| message(file, &offsets, diagnostic))
        .collect();
    format!("[{}]", items.join(","))
}

fn message(file: &SourceFile, offsets: &Offsets, diagnostic: &Diagnostic) -> String {
    let place = |from: usize, to: usize, text_key: &str, text: &str| {
        let mut place = Json::object();
        place.number("from", offsets.utf16(from));
        place.number("to", offsets.utf16(to.max(from)));
        place.text(text_key, text);
        place.finish()
    };
    let mut out = Json::object();
    out.text(
        "severity",
        match diagnostic.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Panic => "panic",
        },
    );
    out.text("code", diagnostic.code);
    out.text("title", &diagnostic.title);
    let main = &diagnostic.main;
    out.raw(
        "main",
        &place(main.span.start, main.span.end, "text", &main.text),
    );
    let others: Vec<String> = (diagnostic.others.iter().take(MAX_OTHERS))
        .map(|label| place(label.span.start, label.span.end, "text", &label.text))
        .collect();
    out.raw("others", &format!("[{}]", others.join(",")));
    if let Some(explanation) = &diagnostic.explanation {
        out.text("explanation", explanation);
    }
    let help: Vec<String> = (diagnostic.help.iter())
        .map(|help| {
            let edits: Vec<String> = (help.edits.iter())
                .map(|edit| place(edit.span.start, edit.span.end, "insert", &edit.replacement))
                .collect();
            let mut out = Json::object();
            out.text("message", &help.message);
            out.raw("edits", &format!("[{}]", edits.join(",")));
            out.finish()
        })
        .collect();
    out.raw("help", &format!("[{}]", help.join(",")));
    // With colours, so that the page can show them as the terminal does.
    out.text("text", &render(file, diagnostic, Color::On));
    out.text(
        "narrow",
        &render_narrow(file, diagnostic, Color::On, NARROW),
    );
    out.finish()
}

#[cfg(test)]
mod tests;
