//! Messages of the compiler, the way an editor shows them.
//!
//! The editor draws the squiggle and shows the code, so a message here is
//! the words of the command line's message without the picture: the title,
//! what stands at the mark, the explanation and every `help:` line. The
//! other places of a message become links, and each one also gets a small
//! mark of its own, so that the words about it show up where it is.

use nawia_diagnostics::{Diagnostic, Label, Severity, Span};
use serde_json::{Value, json};

use crate::Document;
use crate::codes::ANCHORS;

/// The page with an entry for every code.
const ERRORS_PAGE: &str = "https://github.com/zorzalabs/nawia/blob/main/docs/ERRORS.md";

/// A message can have thousands of other places: a file full of semicolons
/// has one for each. An editor gets slow long before that.
const MAX_OTHERS: usize = 100;

// The severities of the protocol.
const ERROR: u8 = 1;
const WARNING: u8 = 2;
const HINT: u8 = 4;

/// The codes for code that does nothing. Editors show such code faded.
const UNNECESSARY: [&str; 3] = ["W0002", "W0004", "W0005"];

/// What to send to the editor about a file: everything that is wrong.
pub(crate) fn publish(uri: &str, document: &Document) -> Value {
    let mut list = Vec::new();
    for diagnostic in &document.analysis.diagnostics {
        list.extend(for_editor(uri, document, diagnostic));
    }
    let mut params = json!({ "uri": uri, "diagnostics": list });
    if document.version.is_number() {
        params["version"] = document.version.clone();
    }
    params
}

/// The message itself, and a hint for each of its other places.
pub(crate) fn for_editor(uri: &str, document: &Document, diagnostic: &Diagnostic) -> Vec<Value> {
    let text = &document.text;
    let range = |span: Span| text.range(visible(document.source(), span));
    let location = |span: Span| json!({ "uri": uri, "range": range(span) });
    let others: Vec<&Label> = diagnostic.others.iter().take(MAX_OTHERS).collect();

    let mut main = json!({
        "range": range(diagnostic.main.span),
        "severity": match diagnostic.severity {
            Severity::Warning => WARNING,
            Severity::Error | Severity::Panic => ERROR,
        },
        "source": "nawia",
        "message": message(diagnostic),
    });
    with_code(&mut main, diagnostic.code);
    if UNNECESSARY.contains(&diagnostic.code) {
        main["tags"] = json!([1]);
    }
    if !others.is_empty() {
        let related = others.iter().map(|label| {
            json!({ "location": location(label.span), "message": words(label, diagnostic) })
        });
        main["relatedInformation"] = related.collect();
    }

    let mut all = vec![main];
    for label in others {
        let mut hint = json!({
            "range": range(label.span),
            "severity": HINT,
            "source": "nawia",
            "message": words(label, diagnostic),
            "relatedInformation": [{
                "location": location(diagnostic.main.span),
                "message": diagnostic.title,
            }],
        });
        with_code(&mut hint, diagnostic.code);
        all.push(hint);
    }
    all
}

/// Everything that the message says in words.
fn message(diagnostic: &Diagnostic) -> String {
    let mut message = diagnostic.title.clone();
    let label = &diagnostic.main.text;
    // Often the label says the title again in other words. Both are shown,
    // because the label is about the exact place, unless it adds nothing.
    if !label.is_empty() && !diagnostic.title.contains(label.as_str()) {
        message += &format!("\n{label}");
    }
    if let Some(explanation) = &diagnostic.explanation {
        message += &format!("\n\n{explanation}");
    }
    for help in &diagnostic.help {
        message += &format!("\n\nhelp: {}", help.message);
    }
    message
}

/// What to say at another place of a message.
fn words(label: &Label, diagnostic: &Diagnostic) -> String {
    match label.text.is_empty() {
        // The same mistake once more, as in a file full of semicolons.
        true => diagnostic.title.clone(),
        false => label.text.clone(),
    }
}

/// Adds the code, with a link to its entry in the documentation.
fn with_code(message: &mut Value, code: &str) {
    if code.is_empty() {
        return;
    }
    message["code"] = json!(code);
    if let Some((_, anchor)) = ANCHORS.iter().find(|(known, _)| *known == code) {
        message["codeDescription"] = json!({ "href": format!("{ERRORS_PAGE}#{anchor}") });
    }
}

/// An editor can't underline nothing. A span without any text, such as the
/// place where a `)` is missing, is stretched to the character after it,
/// or to the one before it at the end of a line.
fn visible(source: &str, span: Span) -> Span {
    if !span.is_empty() {
        return span;
    }
    let at = span.start.min(source.len());
    let is_end = |c: char| c == '\n' || c == '\r';
    if let Some(next) = source.get(at..).and_then(|rest| rest.chars().next())
        && !is_end(next)
    {
        return Span::new(at, at + next.len_utf8());
    }
    match source
        .get(..at)
        .and_then(|before| before.chars().next_back())
    {
        Some(before) if !is_end(before) => Span::new(at - before.len_utf8(), at),
        _ => span,
    }
}
