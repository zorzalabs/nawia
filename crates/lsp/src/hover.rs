//! What a name stands for: its type and its documentation when the pointer
//! rests on it, and the way to its declaration.

use nawia_diagnostics::Span;
use nawia_syntax::ast::ItemKind;
use nawia_syntax::{CommentKind, Parsed};
use nawia_types::notes::{Owner, VariableKind, What};
use nawia_types::{NAMES, Type};
use serde_json::{Value, json};

use crate::Document;

/// What to show when the pointer rests on a place.
pub(crate) fn hover(document: &Document, offset: usize) -> Value {
    let Some(note) = document.analysis.at(offset) else {
        return Value::Null;
    };
    let (code, words) = describe(document, &note.what);
    let mut text = format!("```nawia\n{code}\n```");
    if !words.is_empty() {
        text += &format!("\n\n---\n\n{words}");
    }
    json!({
        "contents": { "kind": "markdown", "value": text },
        "range": document.text.range(note.span),
    })
}

/// Where the name at a place is declared. Nothing for the names of the
/// library, which no file declares.
pub(crate) fn definition(uri: &str, document: &Document, offset: usize) -> Value {
    let analysis = &document.analysis;
    let Some(note) = analysis.at(offset) else {
        return Value::Null;
    };
    let span = match &note.what {
        What::Variable(variable) => variable.declared,
        What::Function(id) => analysis.functions[id.0].span,
        What::Constant(id) => analysis.constants[id.0].span,
        What::Struct(id) => analysis.structs()[id.0].span,
        What::Enum(id) => analysis.enums()[id.0].span,
        What::Field(id, index) => analysis.structs()[id.0].fields[*index].span,
        What::Variant(owner, index) => match analysis.variant(*owner, *index) {
            // The span of a variant has its types too. The name is enough.
            (_, name, _, Some(span)) => Span::new(span.start, span.start + name.len()),
            _ => return Value::Null,
        },
        What::EntryPart(..)
        | What::Method(..)
        | What::BuiltIn(_)
        | What::Pi
        | What::BuiltInType(_) => return Value::Null,
    };
    json!({ "uri": uri, "range": document.text.range(span) })
}

/// A line of code that says what something is, and words about it.
pub(crate) fn describe(document: &Document, what: &What) -> (String, String) {
    let (analysis, parsed) = (&document.analysis, &document.parsed);
    let docs = |name: Span| docs(parsed, document.source(), name);
    match what {
        What::Variable(variable) => {
            let ty = analysis.show(&variable.ty);
            let start = match variable.kind {
                VariableKind::Let => "let ",
                VariableKind::Var => "var ",
                VariableKind::Param | VariableKind::Loop | VariableKind::Pattern => "",
            };
            let words = match variable.kind {
                VariableKind::Param => "A parameter.",
                VariableKind::Loop => "The variable of a `for` loop.",
                VariableKind::Pattern => "A name from a pattern of `match`.",
                VariableKind::Let | VariableKind::Var => "",
            };
            (format!("{start}{}: {ty}", variable.name), words.to_string())
        }
        What::Function(id) => {
            let span = analysis.functions[id.0].span;
            (analysis.signature(*id), docs(span))
        }
        What::Constant(id) => {
            let constant = &analysis.constants[id.0];
            let code = format!("let {}: {}", constant.name, analysis.show(&constant.ty));
            (code, docs(constant.span))
        }
        What::Struct(id) => {
            let of = &analysis.structs()[id.0];
            let fields = of.fields.iter();
            let fields =
                fields.map(|field| format!("{}: {}", field.name, analysis.show(&field.ty)));
            (
                list(&format!("struct {}", of.name), fields.collect()),
                docs(of.span),
            )
        }
        What::Enum(id) => {
            let of = &analysis.enums()[id.0];
            let variants = (0..of.variants.len()).map(|index| {
                let (_, name, types, _) = analysis.variant(Owner::Enum(*id), index);
                with_types(name, &types)
            });
            (
                list(&format!("enum {}", of.name), variants.collect()),
                docs(of.span),
            )
        }
        What::Variant(owner, index) => {
            let (of, name, types, _) = analysis.variant(*owner, *index);
            let words = match owner {
                Owner::Enum(_) => String::new(),
                Owner::Option | Owner::Result => type_words(of).to_string(),
            };
            (format!("{of}.{}", with_types(name, &types)), words)
        }
        What::Field(id, index) => {
            let of = &analysis.structs()[id.0];
            let field = &of.fields[*index];
            let code = format!("{}.{}: {}", of.name, field.name, analysis.show(&field.ty));
            (code, String::new())
        }
        What::EntryPart(entry, index) => {
            let part = entry.parts().get(*index).map(|part| analysis.show(part));
            let name = ["key", "value"][*index];
            let code = format!(
                "{}.{name}: {}",
                analysis.show(entry),
                part.unwrap_or_default()
            );
            (code, "One key of a map, with its value.".to_string())
        }
        What::Method(method, on) => {
            let info = analysis.method(*method);
            let ty = analysis.method_type(*method, on);
            let code = format!("{}.{}", analysis.show(on), ty.replacen("fn", info.name, 1));
            let mut words = info.doc.to_string();
            if info.changes {
                let what = match on {
                    Type::Map(..) => "map",
                    _ => "array",
                };
                words += &format!(
                    "\n\nIt changes the {what} in place, so the {what} has to be a `var`."
                );
            }
            (code, words)
        }
        What::BuiltIn(function) => library_name(function.name()),
        What::Pi => library_name("pi"),
        What::BuiltInType(name) => (name.to_string(), type_words(name).to_string()),
    }
}

/// `Circle(Point, Float)`, or only the name if it holds nothing.
fn with_types(name: &str, types: &[String]) -> String {
    match types.is_empty() {
        true => name.to_string(),
        false => format!("{name}({})", types.join(", ")),
    }
}

/// `struct Point { x: Float, y: Float }`, on several lines if it is long.
fn list(start: &str, parts: Vec<String>) -> String {
    let one_line = format!("{start} {{ {} }}", parts.join(", "));
    match parts.is_empty() {
        true => format!("{start} {{}}"),
        false if one_line.chars().count() <= 60 => one_line,
        false => {
            let lines: Vec<String> = parts.iter().map(|part| format!("  {part},\n")).collect();
            format!("{start} {{\n{}}}", lines.concat())
        }
    }
}

/// A function or constant that every program has.
fn library_name(name: &str) -> (String, String) {
    let info = (NAMES.iter().find(|info| info.name == name)).expect("the table has every name");
    let code = match info.signature.strip_prefix("fn") {
        Some(rest) => format!("{name}{rest}"),
        None => format!("{name}: {}", info.signature),
    };
    (code, info.doc.to_string())
}

/// A sentence about a type that every program has.
fn type_words(name: &str) -> &'static str {
    match name {
        "Int" => "A whole number with 64 bits, from -9223372036854775808 to 9223372036854775807.",
        "Float" => "A number with a fraction, with 64 bits.",
        "Bool" => "`true` or `false`.",
        "String" => "Text.",
        "Unit" => {
            "The type of `()`, the value that says nothing. A function without a result type returns it."
        }
        "Array" => "A row of values of one type: `[1, 2, 3]`.",
        "Map" => {
            "Keys with a value each: `[\"a\": 1]`. The keys are Strings, Ints or Bools, and stay in the order in which they were added."
        }
        "MapEntry" => "One key of a map with its value, as `entries()` gives them.",
        "Option" => "A value that may be missing: `Some(value)` or `None`.",
        "Result" => "What something that can fail gives back: `Ok(value)` or `Err(error)`.",
        _ => "",
    }
}

/// The `///` lines right above the declaration with this name.
pub(crate) fn docs(parsed: &Parsed, source: &str, name: Span) -> String {
    let item = parsed.program.items.iter().find(|item| {
        let item_name = match &item.kind {
            ItemKind::Function(item) => &item.name,
            ItemKind::Struct(item) => &item.name,
            ItemKind::Enum(item) => &item.name,
            ItemKind::Constant(item) => &item.name,
        };
        item_name.span == name
    });
    let Some(item) = item else {
        return String::new();
    };
    let mut lines: Vec<&str> = Vec::new();
    let mut below = item.span.start;
    let comments = parsed.comments.iter().rev();
    for comment in comments.filter(|comment| comment.span.end <= item.span.start) {
        // Only white space with one line end may stand between a line of
        // the documentation and what comes below it.
        let between = source.get(comment.span.end..below).unwrap_or("x");
        let is_next = between.trim().is_empty() && between.matches('\n').count() == 1;
        if comment.kind != CommentKind::Doc || !is_next {
            break;
        }
        let text = source
            .get(comment.span.start..comment.span.end)
            .unwrap_or("");
        let text = text.trim_start_matches('/');
        lines.push(text.strip_prefix(' ').unwrap_or(text).trim_end());
        below = comment.span.start;
    }
    lines.reverse();
    lines.join("\n")
}
