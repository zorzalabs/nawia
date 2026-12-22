//! What can be written at the cursor.
//!
//! After a dot come the fields of the value, then the methods of the
//! library, then every function of the program whose first parameter takes
//! the value: `x.f(y)` is another way to write `f(x, y)`, so this is how
//! functions are found. Anywhere else come the names that can be seen from
//! there.
//!
//! The server doesn't work out on its own which names those are. It puts a
//! name that no program has where the cursor is, checks that text, and the
//! checker says what it knows at that name (see `nawia_types::notes`).

use nawia_diagnostics::Span;
use nawia_syntax::{TokenKind, lex, parse};
use nawia_types::notes::{Analysis, CURSOR, Cursor, Owner, Variable, What};
use nawia_types::{FunctionId, NAMES, Options, Type, analyze};
use serde_json::{Value, json};

use crate::Document;
use crate::hover::describe;
use crate::text::Text;

// The kinds of completions in the protocol.
const METHOD: u8 = 2;
const FUNCTION: u8 = 3;
const FIELD: u8 = 5;
const VARIABLE: u8 = 6;
const ENUM: u8 = 13;
const KEYWORD: u8 = 14;
const ENUM_MEMBER: u8 = 20;
const CONSTANT: u8 = 21;
const STRUCT: u8 = 22;

/// The words that can start or be part of a statement.
const KEYWORDS: [&str; 13] = [
    "let", "var", "if", "else", "match", "while", "for", "in", "return", "break", "continue",
    "true", "false",
];

/// The words that can start a declaration.
const DECLARATIONS: [&str; 4] = ["fn", "struct", "enum", "let"];

const TYPES: [&str; 9] = [
    "Int", "Float", "Bool", "String", "Unit", "Array", "Map", "Option", "Result",
];

/// The place that a completion is for.
struct Place<'a> {
    /// The text with the cursor's name in it, and what the checker says.
    document: &'a Document,
    /// The word that is being typed, which a completion replaces.
    word: Span,
    /// Where the word is, for the editor.
    range: Value,
    /// Whether the editor can put the cursor between the `( )` of a call.
    snippets: bool,
    /// Whether a `(` follows the word already.
    has_parentheses: bool,
}

pub(crate) fn complete(document: &Document, offset: usize, snippets: bool) -> Vec<Value> {
    let source = document.source();
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let before = source[..offset].trim_end_matches(is_word);
    let after = source[offset..].trim_start_matches(is_word);
    let word = Span::new(before.len(), source.len() - after.len());
    // A number is not a name, and nothing completes it.
    let starts_with_digit = source[word.start..].starts_with(|c: char| c.is_ascii_digit());
    if starts_with_digit || is_text(source, offset) {
        return Vec::new();
    }
    let code_before = before.trim_end();
    let is_after_dot = code_before.ends_with('.') && !code_before.ends_with("..");
    if is_after_dot
        && let Some(items) = variants_after(document, &code_before[..code_before.len() - 1], word)
    {
        return items;
    }

    // The same text with the cursor's name in the place of the word.
    let marked = format!("{before}{CURSOR}{after}");
    let parsed = parse(&marked);
    let analysis = analyze(&marked, &parsed, Options::default());
    let marked = Document {
        text: Text::new(marked),
        version: Value::Null,
        parsed,
        analysis,
    };
    let place = Place {
        document: &marked,
        word,
        range: document.text.range(word),
        snippets,
        has_parentheses: after.starts_with('('),
    };
    match (&marked.analysis.cursor, is_after_dot) {
        (Some(Cursor::AfterDot { ty, base }), true) => place.after_dot(ty, *base),
        (Some(Cursor::Name(variables)), false) => place.names(variables),
        // The checker didn't come to the cursor, or found it somewhere
        // unexpected. Then only the shape of the code says what fits.
        (_, true) => Vec::new(),
        (_, false) => place.without_checker(code_before),
    }
}

/// Whether a place is inside of a comment or of the text of a string. The
/// code between `{ }` in a string is code.
fn is_text(source: &str, offset: usize) -> bool {
    let lexed = lex(source);
    let in_comment =
        |comment: &nawia_syntax::Comment| comment.span.start < offset && offset <= comment.span.end;
    if lexed.comments.iter().any(in_comment) {
        return true;
    }
    // What the place is inside of, the innermost last: `true` for a string.
    let mut around = Vec::new();
    for token in lexed
        .tokens
        .iter()
        .take_while(|token| token.span.start < offset)
    {
        match token.kind {
            TokenKind::StringStart => around.push(true),
            TokenKind::InterpolationStart => around.push(false),
            // A quote that the lexer added to repair a string has no place
            // in the text, and the cursor can't be behind it.
            TokenKind::StringEnd | TokenKind::InterpolationEnd if token.span.end <= offset => {
                around.pop();
            }
            _ => {}
        }
    }
    around.last() == Some(&true)
}

/// After `Shape.`, the variants of the enum `Shape`.
fn variants_after(document: &Document, before_dot: &str, word: Span) -> Option<Vec<Value>> {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let name = &before_dot[before_dot.trim_end_matches(is_word).len()..];
    let analysis = &document.analysis;
    let owner = analysis.enum_called(name)?;
    let range = document.text.range(word);
    let items = (0..analysis.variant_count(owner)).map(|index| {
        let (_, name, ..) = analysis.variant(owner, index);
        let (code, words) = describe(document, &What::Variant(owner, index));
        let mut item = item(name, ENUM_MEMBER, &code, &words);
        item["sortText"] = json!(format!("{index:04}"));
        item["textEdit"] = json!({ "range": range, "newText": name });
        item
    });
    Some(items.collect())
}

/// A completion, with what the editor shows next to it and below it.
fn item(label: &str, kind: u8, detail: &str, words: &str) -> Value {
    let mut item = json!({ "label": label, "kind": kind });
    if !detail.is_empty() {
        item["detail"] = json!(detail);
    }
    if !words.is_empty() {
        item["documentation"] = json!({ "kind": "markdown", "value": words });
    }
    item
}

impl Place<'_> {
    fn analysis(&self) -> &Analysis {
        &self.document.analysis
    }

    /// Puts `text` in the place of the word.
    fn insert(&self, item: &mut Value, text: &str) {
        item["textEdit"] = json!({ "range": self.range, "newText": text });
    }

    /// Puts a call in the place of the word. `first` is what stands in the
    /// `( )` already, and `takes_more` says whether more has to follow. The
    /// cursor goes where typing goes on.
    fn insert_call(&self, item: &mut Value, name: &str, first: &str, takes_more: bool) {
        if self.has_parentheses {
            return self.insert(item, name);
        }
        if !self.snippets {
            return self.insert(item, &format!("{name}({first})"));
        }
        // In a snippet, `$0` is where the cursor ends up, and these three
        // characters have to be escaped.
        let escaped = |text: &str| {
            text.replace('\\', "\\\\")
                .replace('$', "\\$")
                .replace('}', "\\}")
        };
        let (name, first) = (escaped(name), escaped(first));
        let text = match (first.is_empty(), takes_more) {
            (_, false) => format!("{name}({first})$0"),
            (true, true) => format!("{name}($0)"),
            (false, true) => format!("{name}({first}, $0)"),
        };
        self.insert(item, &text);
        item["insertTextFormat"] = json!(2);
    }

    /// After a dot: fields, then methods, then the functions that fit.
    fn after_dot(&self, ty: &Type, base: Span) -> Vec<Value> {
        let analysis = self.analysis();
        let mut items = Vec::new();
        let mut fields: Vec<&str> = Vec::new();
        match ty {
            Type::Struct(id) => {
                for (index, field) in analysis.structs()[id.0].fields.iter().enumerate() {
                    let (code, words) = describe(self.document, &What::Field(*id, index));
                    let mut item = item(&field.name, FIELD, &code, &words);
                    self.insert(&mut item, &field.name);
                    item["sortText"] = json!(format!("0{index:04}"));
                    items.push(item);
                    fields.push(&field.name);
                }
            }
            Type::MapEntry(..) => {
                for (index, name) in ["key", "value"].into_iter().enumerate() {
                    let what = What::EntryPart(ty.clone(), index);
                    let (code, words) = describe(self.document, &what);
                    let mut item = item(name, FIELD, &code, &words);
                    self.insert(&mut item, name);
                    item["sortText"] = json!(format!("0{index:04}"));
                    items.push(item);
                }
            }
            _ => {}
        }
        let methods = analysis.methods_of(ty);
        for info in &methods {
            // A field with the same name comes first, so the method can't
            // be called like this.
            if fields.contains(&info.name) {
                continue;
            }
            let what = What::Method(info.method, ty.clone());
            let (code, words) = describe(self.document, &what);
            let mut item = item(info.name, METHOD, &code, &words);
            let takes_values = !info.signature.starts_with("fn()");
            self.insert_call(&mut item, info.name, "", takes_values);
            item["sortText"] = json!(format!("1{}", info.name));
            items.push(item);
        }
        for (index, function) in analysis.functions.iter().enumerate() {
            let id = FunctionId(index);
            let is_method = methods.iter().any(|info| info.name == function.name);
            if is_method || !analysis.is_called(id) || !analysis.takes_first(id, ty) {
                continue;
            }
            let (code, words) = describe(self.document, &What::Function(id));
            let takes_more = function.params.len() > 1;
            let mut item = item(&function.name, FUNCTION, &code, &words);
            if fields.contains(&function.name.as_str()) {
                // `x.f` is the field, so the function has to be written in
                // front: `f(x, ...)`. The value and its dot go away.
                let value = self.document.source().get(base.start..base.end);
                let value = value.unwrap_or_default();
                let more = if takes_more { ", ..." } else { "" };
                item["label"] = json!(format!("{}({value}{more})", function.name));
                // The editor compares what is typed with this.
                item["filterText"] = json!(function.name);
                self.insert_call(&mut item, &function.name, value, takes_more);
                let before = Span::new(base.start, self.word.start);
                item["additionalTextEdits"] = json!([{
                    "range": self.document.text.range(before),
                    "newText": "",
                }]);
            } else {
                self.insert_call(&mut item, &function.name, "", takes_more);
            }
            item["sortText"] = json!(format!("2{}", function.name));
            items.push(item);
        }
        items
    }

    /// Where a name can stand: everything that can be seen from there.
    fn names(&self, variables: &[Variable]) -> Vec<Value> {
        let analysis = self.analysis();
        let mut items = Vec::new();
        for variable in variables {
            let (code, words) = describe(self.document, &What::Variable(variable.clone()));
            let mut item = item(&variable.name, VARIABLE, &code, &words);
            self.insert(&mut item, &variable.name);
            // What is declared nearby comes first.
            item["sortText"] = json!(format!("0{}", variable.name));
            items.push(item);
        }
        let is_hidden = |name: &str| variables.iter().any(|variable| variable.name == name);
        for (index, function) in analysis.functions.iter().enumerate() {
            let id = FunctionId(index);
            if !analysis.is_called(id) || is_hidden(&function.name) || function.name == "main" {
                continue;
            }
            let (code, words) = describe(self.document, &What::Function(id));
            let mut item = item(&function.name, FUNCTION, &code, &words);
            self.insert_call(&mut item, &function.name, "", !function.params.is_empty());
            item["sortText"] = json!(format!("1{}", function.name));
            items.push(item);
        }
        for (index, constant) in analysis.constants.iter().enumerate() {
            // The cursor's name itself can be the start of a constant.
            if is_hidden(&constant.name) || constant.name.is_empty() || constant.name == CURSOR {
                continue;
            }
            let what = What::Constant(nawia_types::ConstantId(index));
            let (code, words) = describe(self.document, &what);
            let mut item = item(&constant.name, CONSTANT, &code, &words);
            self.insert(&mut item, &constant.name);
            item["sortText"] = json!(format!("1{}", constant.name));
            items.push(item);
        }
        for info in NAMES.iter().filter(|info| !is_hidden(info.name)) {
            let is_function = info.signature.starts_with("fn");
            let code = match is_function {
                true => info.signature.replacen("fn", info.name, 1),
                false => format!("{}: {}", info.name, info.signature),
            };
            let kind = if is_function { FUNCTION } else { CONSTANT };
            let mut item = item(info.name, kind, &code, info.doc);
            match is_function {
                true => self.insert_call(&mut item, info.name, "", true),
                false => self.insert(&mut item, info.name),
            }
            item["sortText"] = json!(format!("2{}", info.name));
            items.push(item);
        }
        // Variants, with their own enum's first. `Option` and `Result`
        // are numbers 0 and 1 for every program.
        let owners = [Owner::Option, Owner::Result].into_iter();
        let enums =
            (0..analysis.enums().len()).map(|index| Owner::Enum(nawia_types::EnumId(index)));
        for owner in enums.chain(owners) {
            for index in 0..analysis.variant_count(owner) {
                let (_, name, types, _) = analysis.variant(owner, index);
                if name.is_empty() {
                    continue;
                }
                let (code, words) = describe(self.document, &What::Variant(owner, index));
                let mut item = item(name, ENUM_MEMBER, &code, &words);
                match types.is_empty() {
                    true => self.insert(&mut item, name),
                    false => self.insert_call(&mut item, name, "", true),
                }
                item["sortText"] = json!(format!("3{name}"));
                items.push(item);
            }
        }
        items.extend(self.types(false));
        for keyword in KEYWORDS {
            let mut item = item(keyword, KEYWORD, "", "");
            self.insert(&mut item, keyword);
            item["sortText"] = json!(format!("5{keyword}"));
            items.push(item);
        }
        items
    }

    /// The structs and enums of the program, and with `built_in` also the
    /// types that every program has.
    fn types(&self, built_in: bool) -> Vec<Value> {
        let analysis = self.analysis();
        let mut items = Vec::new();
        for (index, of) in analysis.structs().iter().enumerate() {
            let what = What::Struct(nawia_types::StructId(index));
            items.push((of.name.as_str(), STRUCT, describe(self.document, &what)));
        }
        for (index, of) in analysis.enums().iter().enumerate() {
            let what = What::Enum(nawia_types::EnumId(index));
            items.push((of.name.as_str(), ENUM, describe(self.document, &what)));
        }
        if built_in {
            for name in TYPES {
                // Only the words: the code would be the name once more.
                let (_, words) = describe(self.document, &What::BuiltInType(name));
                items.push((name, STRUCT, (String::new(), words)));
            }
        }
        let items = items.into_iter().filter(|(name, ..)| !name.is_empty());
        let items = items.map(|(name, kind, (code, words))| {
            let mut item = item(name, kind, &code, &words);
            self.insert(&mut item, name);
            item["sortText"] = json!(format!("4{name}"));
            item
        });
        items.collect()
    }

    /// Completions for a place that the checker doesn't look at, such as
    /// a type or the start of a declaration.
    fn without_checker(&self, code_before: &str) -> Vec<Value> {
        // After these comes a type: `x: `, `-> `, `Array<`.
        if code_before.ends_with([':', '<']) || code_before.ends_with("->") {
            return self.types(true);
        }
        let parsed = &self.document.parsed;
        let is_inside = |span: Span| span.start < self.word.start && self.word.start < span.end;
        let in_declaration = parsed.program.items.iter().any(|item| is_inside(item.span));
        // A new name comes after these words, and nobody can guess it.
        let last_word = code_before
            .rsplit(|c: char| !c.is_ascii_alphanumeric())
            .next();
        let names_something = matches!(
            last_word,
            Some("fn" | "struct" | "enum" | "let" | "var" | "for")
        );
        if in_declaration || names_something {
            return Vec::new();
        }
        let items = DECLARATIONS
            .into_iter()
            .enumerate()
            .map(|(index, keyword)| {
                let mut item = item(keyword, KEYWORD, "", "");
                self.insert(&mut item, keyword);
                item["sortText"] = json!(index.to_string());
                item
            });
        items.collect()
    }
}
