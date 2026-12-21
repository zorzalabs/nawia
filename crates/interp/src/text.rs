//! Values as text. Printing, interpolation and `to_string` all come here.

use std::borrow::Cow;

use nawia_diagnostics::Span;
use nawia_types::tree::Program;

use crate::machine::{Machine, Run};
use crate::map::Key;
use crate::value::{Owner, Value};

/// What is still to be written.
enum Todo<'v> {
    Text(Cow<'static, str>),
    Value(&'v Value),
}

impl Machine<'_> {
    /// The text of a value. If it becomes text because of some code, `span` is
    /// that code.
    pub fn text(&mut self, value: &Value, span: Span) -> Run<String> {
        match value {
            Value::String(text) => Ok(text.to_string()),
            _ => self.text_inside(value, span),
        }
    }

    /// The text of a value as it looks inside of another one, where a String
    /// has quotes.
    pub fn text_inside(&mut self, value: &Value, span: Span) -> Run<String> {
        let program = self.program();
        let mut out = String::new();
        // A list instead of recursion, because values can be nested deeper
        // than the call stack allows. The next thing to write comes last.
        let mut todo = vec![Todo::Value(value)];
        while let Some(next) = todo.pop() {
            let value = match next {
                Todo::Text(text) => {
                    out.push_str(&text);
                    continue;
                }
                Todo::Value(value) => value,
            };
            let own = match value {
                Value::Struct(id, _) => program.structs[id.0].to_string,
                Value::Variant(Owner::Enum(id), ..) => program.enums[*id as usize].to_string,
                _ => None,
            };
            if let Some(function) = own {
                match self.call_function(function, vec![value.clone()], span)? {
                    Value::String(text) => out.push_str(&text),
                    _ => unreachable!("the checker wants a String from every `to_string`"),
                }
                continue;
            }
            match value {
                Value::Unit => out.push_str("()"),
                Value::Int(value) => out.push_str(&value.to_string()),
                // This has the fewest digits that give the same number again,
                // and always a point, an exponent or a name.
                Value::Float(value) => out.push_str(&format!("{value:?}")),
                Value::Bool(value) => out.push_str(&value.to_string()),
                Value::String(text) => quote(text, &mut out),
                Value::Array(items) => {
                    out.push('[');
                    todo.push(Todo::Text("]".into()));
                    list(items, &mut todo);
                }
                Value::Map(table) if table.is_empty() => out.push_str("[:]"),
                Value::Map(table) => {
                    out.push('[');
                    todo.push(Todo::Text("]".into()));
                    let entries: Vec<(&Key, &Value)> = table.entries().collect();
                    for (i, (key, value)) in entries.into_iter().enumerate().rev() {
                        todo.push(Todo::Value(value));
                        let comma = if i == 0 { "" } else { ", " };
                        todo.push(Todo::Text(format!("{comma}{}: ", key_text(key)).into()));
                    }
                }
                Value::Entry(parts) => {
                    out.push_str("MapEntry { key: ");
                    todo.push(Todo::Text(" }".into()));
                    todo.push(Todo::Value(&parts[1]));
                    todo.push(Todo::Text(", value: ".into()));
                    todo.push(Todo::Value(&parts[0]));
                }
                Value::Struct(id, fields) => {
                    let declared = &program.structs[id.0];
                    out.push_str(&declared.name);
                    out.push_str(" { ");
                    todo.push(Todo::Text(" }".into()));
                    for (i, value) in fields.iter().enumerate().rev() {
                        todo.push(Todo::Value(value));
                        let comma = if i == 0 { "" } else { ", " };
                        let name = &declared.fields[i].name;
                        todo.push(Todo::Text(format!("{comma}{name}: ").into()));
                    }
                }
                Value::Variant(owner, index, values) => {
                    out.push_str(variant_name(&program, *owner, *index));
                    if !values.is_empty() {
                        out.push('(');
                        todo.push(Todo::Text(")".into()));
                        list(values, &mut todo);
                    }
                }
                // The checker allows this only where nothing else would make
                // sense, as in the message of a failed `expect`.
                Value::Function(_) => out.push_str("<function>"),
            }
        }
        Ok(out)
    }
}

/// Plans to write values with commas between them.
fn list<'v>(values: &'v [Value], todo: &mut Vec<Todo<'v>>) {
    for (i, value) in values.iter().enumerate().rev() {
        todo.push(Todo::Value(value));
        if i > 0 {
            todo.push(Todo::Text(", ".into()));
        }
    }
}

fn variant_name(program: &Program, owner: Owner, index: u32) -> &str {
    match (owner, index) {
        (Owner::Option, 0) => "Some",
        (Owner::Option, _) => "None",
        (Owner::Result, 0) => "Ok",
        (Owner::Result, _) => "Err",
        (Owner::Enum(id), _) => &program.enums[id as usize].variants[index as usize].name,
    }
}

/// A key of a map as text, the way it looks inside of a value.
pub(crate) fn key_text(key: &Key) -> String {
    match key {
        Key::Int(value) => value.to_string(),
        Key::Bool(value) => value.to_string(),
        Key::String(text) => {
            let mut out = String::new();
            quote(text, &mut out);
            out
        }
    }
}

/// Writes text with quotes, so that it is clear where it ends.
fn quote(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\0"),
            _ => out.push(c),
        }
    }
    out.push('"');
}
