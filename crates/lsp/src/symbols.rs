//! The outline of a file: its functions, structs, enums and constants.

use nawia_diagnostics::Span;
use nawia_syntax::ast::{ItemKind, Name};
use serde_json::{Value, json};

use crate::Document;

// The kinds of symbols in the protocol.
const FIELD: u8 = 8;
const ENUM: u8 = 10;
const FUNCTION: u8 = 12;
const CONSTANT: u8 = 14;
const ENUM_MEMBER: u8 = 22;
const STRUCT: u8 = 23;

pub(crate) fn symbols(document: &Document) -> Value {
    let text = &document.text;
    let symbol = |name: &Name, kind: u8, all: Span, children: Vec<Value>| {
        // A name that is missing is already reported, and the editor
        // wants every symbol to have one.
        (!name.is_missing()).then(|| {
            json!({
                "name": name.text,
                "kind": kind,
                "range": text.range(all.to(name.span)),
                "selectionRange": text.range(name.span),
                "children": children,
            })
        })
    };
    let items = document.parsed.program.items.iter().filter_map(|item| {
        let (name, kind, children) = match &item.kind {
            ItemKind::Function(item) => (&item.name, FUNCTION, Vec::new()),
            ItemKind::Constant(item) => (&item.name, CONSTANT, Vec::new()),
            ItemKind::Struct(item) => {
                let fields = item.fields.iter().filter_map(|field| {
                    symbol(
                        &field.name,
                        FIELD,
                        field.name.span.to(field.ty.span),
                        Vec::new(),
                    )
                });
                (&item.name, STRUCT, fields.collect())
            }
            ItemKind::Enum(item) => {
                let variants = (item.variants.iter()).filter_map(|variant| {
                    symbol(&variant.name, ENUM_MEMBER, variant.span, Vec::new())
                });
                (&item.name, ENUM, variants.collect())
            }
        };
        symbol(name, kind, item.span, children)
    });
    items.collect()
}
