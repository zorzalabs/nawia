//! Changes to the text that the server offers: the fixes that messages
//! suggest, and the one layout of `nawia fmt`.

use nawia_diagnostics::Span;
use serde_json::{Value, json};

use crate::Document;
use crate::diagnostics::for_editor;

/// The fixes for the messages at a range of the text. Every `help:` line
/// with an exact edit becomes one.
pub(crate) fn quick_fixes(uri: &str, document: &Document, range: &Value, sent: &Value) -> Value {
    let text = &document.text;
    let start = text.offset_of(&range["start"]);
    let end = text.offset_of(&range["end"]).max(start);
    let touches = |span: Span| span.start <= end && start <= span.end;
    let mut actions = Vec::new();
    for diagnostic in &document.analysis.diagnostics {
        // A fix is offered at the mistake and at each of its other places.
        let places = [&diagnostic.main].into_iter().chain(&diagnostic.others);
        if !places.into_iter().any(|label| touches(label.span)) {
            continue;
        }
        let ours = for_editor(uri, document, diagnostic).swap_remove(0);
        // The editor wants to hear its own copy of the message again.
        let sent = sent
            .as_array()
            .into_iter()
            .flatten()
            .find(|sent| sent["range"] == ours["range"] && sent["code"] == ours["code"]);
        let fixes = diagnostic.help.iter().filter(|help| !help.edits.is_empty());
        let is_only = fixes.clone().count() == 1;
        for help in fixes {
            let edits = help
                .edits
                .iter()
                .map(|edit| json!({ "range": text.range(edit.span), "newText": edit.replacement }));
            let edits: Vec<Value> = edits.collect();
            actions.push(json!({
                "title": title(&help.message),
                "kind": "quickfix",
                "diagnostics": [sent.unwrap_or(&ours)],
                "isPreferred": is_only,
                "edit": { "changes": { uri: edits } },
            }));
        }
    }
    Value::Array(actions)
}

/// A `help:` line as the name of a fix in a menu: with a capital, and as a
/// statement. "did you mean `length`?" becomes "Change to `length`".
fn title(help: &str) -> String {
    if let Some(name) = help.strip_prefix("did you mean ")
        && let Some(name) = name.strip_suffix('?')
    {
        return format!("Change to {name}");
    }
    let mut letters = help.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// The edits that give the file the layout of `nawia fmt`. A file with a
/// syntax mistake is not touched, and its messages say why.
pub(crate) fn format(document: &Document) -> Value {
    let old = document.source();
    let Ok(new) = nawia_syntax::format(old) else {
        return Value::Null;
    };
    // Only the lines that differ are replaced, so that the cursor and the
    // view of the editor stay where they are.
    let same_start: usize = (old.split_inclusive('\n').zip(new.split_inclusive('\n')))
        .take_while(|(a, b)| a == b)
        .map(|(line, _)| line.len())
        .sum();
    let (old_rest, new_rest) = (&old[same_start..], &new[same_start..]);
    let same_end: usize = (old_rest
        .rsplit_inclusive('\n')
        .zip(new_rest.rsplit_inclusive('\n')))
    .take_while(|(a, b)| a == b)
    .map(|(line, _)| line.len())
    .sum();
    let span = Span::new(same_start, old.len() - same_end);
    let replacement = &new_rest[..new_rest.len() - same_end];
    if span.is_empty() && replacement.is_empty() {
        return json!([]);
    }
    json!([{ "range": document.text.range(span), "newText": replacement }])
}

/// The lines of a text from the last to the first, each with the line end
/// in front of it. So equal ends of two texts give equal pieces.
trait FromTheEnd {
    fn rsplit_inclusive(&self, end: char) -> impl Iterator<Item = &str>;
}

impl FromTheEnd for str {
    fn rsplit_inclusive(&self, end: char) -> impl Iterator<Item = &str> {
        let mut rest = self;
        std::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            let at = rest.rfind(end).unwrap_or(0);
            let piece = &rest[at..];
            rest = &rest[..at];
            Some(piece)
        })
    }
}
