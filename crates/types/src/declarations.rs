//! The first step: collects what the program declares, so that the order of
//! the declarations doesn't matter.

use std::collections::{HashMap, HashSet};

use nawia_diagnostics::{Edit, Span};
use nawia_syntax::{Parsed, ast};

use crate::reports::Reports;
use crate::similar::similar;
use crate::tree::{Enum, Field, Struct, Variant};
use crate::types::BUILT_IN;
use crate::{EnumId, StructId, Type, errors};

/// What a name of a type stands for, if the program declares it.
#[derive(Debug, Clone, Copy)]
enum Declared {
    Struct(StructId),
    Enum(EnumId),
}

/// Everything that is declared outside of functions.
#[derive(Debug, Default)]
pub(crate) struct Globals {
    pub structs: Vec<Struct>,
    pub enums: Vec<Enum>,
    types: HashMap<String, Declared>,
    /// Types whose declaration is broken in a way that makes their uses look
    /// wrong too.
    broken: HashSet<String>,
    /// Names in code that the parser couldn't understand. They may have been
    /// meant as declarations, so it is better not to call them unknown.
    pub lost: HashSet<String>,
}

/// The words in a piece of code.
pub(crate) fn words(source: &str, span: Span) -> impl Iterator<Item = String> {
    let code = source.get(span.start..span.end).unwrap_or("");
    code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .map(str::to_string)
}

impl Globals {
    /// Collects all declarations of a program.
    pub fn collect(source: &str, parsed: &Parsed, reports: &mut Reports) -> Self {
        let mut globals = Globals::default();
        for diagnostic in &parsed.diagnostics {
            for label in [&diagnostic.main].into_iter().chain(&diagnostic.others) {
                globals.lost.extend(words(source, label.span));
            }
        }
        // First only the names, because the types in a declaration can be
        // declared further down.
        for item in &parsed.program.items {
            let (name, declared) = match &item.kind {
                ast::ItemKind::Struct(item) => {
                    globals.structs.push(Struct {
                        name: item.name.text.clone(),
                        span: item.name.span,
                        fields: Vec::new(),
                    });
                    let id = StructId(globals.structs.len() - 1);
                    (&item.name, Declared::Struct(id))
                }
                ast::ItemKind::Enum(item) => {
                    globals.enums.push(Enum {
                        name: item.name.text.clone(),
                        span: item.name.span,
                        variants: Vec::new(),
                    });
                    let id = EnumId(globals.enums.len() - 1);
                    (&item.name, Declared::Enum(id))
                }
                _ => continue,
            };
            // `struct Box<T>` is an error, so `Box<Int>` must not be another.
            if source[name.span.end..].trim_start().starts_with('<') {
                globals.broken.insert(name.text.clone());
            }
            globals.declare_type(name, declared, reports);
        }

        let mut structs = 0;
        let mut enums = 0;
        let mut fields_of = Vec::new();
        for item in &parsed.program.items {
            match &item.kind {
                ast::ItemKind::Struct(item) => {
                    globals.structs[structs].fields = globals.fields(&item.fields, reports);
                    fields_of.push(&item.fields[..]);
                    structs += 1;
                }
                ast::ItemKind::Enum(item) => {
                    globals.enums[enums].variants = globals.variants(&item.variants, reports);
                    enums += 1;
                }
                _ => {}
            }
        }
        globals.find_endless_structs(&fields_of, reports);
        globals
    }

    fn declare_type(&mut self, name: &ast::Name, declared: Declared, reports: &mut Reports) {
        if name.is_missing() {
            return;
        }
        if BUILT_IN.iter().any(|(known, _)| *known == name.text) {
            return reports.add(errors::built_in_type(&name.text, name.span));
        }
        if let Some(&first) = self.types.get(&name.text) {
            let first = match first {
                Declared::Struct(id) => self.structs[id.0].span,
                Declared::Enum(id) => self.enums[id.0].span,
            };
            let error = errors::declared_twice("types", &name.text, name.span, first);
            return reports.add(error);
        }
        self.types.insert(name.text.clone(), declared);
    }

    fn fields(&self, fields: &[ast::Field], reports: &mut Reports) -> Vec<Field> {
        report_repeated("fields", fields.iter().map(|field| &field.name), reports);
        (fields.iter())
            .map(|field| Field {
                name: field.name.text.clone(),
                span: field.name.span,
                ty: self.read_type(&field.ty, reports),
            })
            .collect()
    }

    fn variants(&self, variants: &[ast::Variant], reports: &mut Reports) -> Vec<Variant> {
        let names = variants.iter().map(|variant| &variant.name);
        report_repeated("variants", names, reports);
        (variants.iter())
            .map(|variant| Variant {
                name: variant.name.text.clone(),
                span: variant.span,
                types: (variant.types.iter())
                    .map(|ty| self.read_type(ty, reports))
                    .collect(),
            })
            .collect()
    }

    /// Works out which type is meant by the code of a type.
    pub fn read_type(&self, ty: &ast::Type, reports: &mut Reports) -> Type {
        let (name, args) = match &ty.kind {
            ast::TypeKind::Error => return Type::Error,
            ast::TypeKind::Function { params, result } => {
                let params = params.iter().map(|ty| self.read_type(ty, reports));
                let params = params.collect();
                let result = match result {
                    Some(result) => self.read_type(result, reports),
                    None => Type::Unit,
                };
                return Type::Function(params, Box::new(result));
            }
            ast::TypeKind::Named { name, args } => (name, args),
        };
        let mut types: Vec<Type> = args.iter().map(|ty| self.read_type(ty, reports)).collect();
        if name.is_missing() || self.broken.contains(&name.text) {
            return Type::Error;
        }
        let built_in = BUILT_IN.iter().find(|(known, _)| *known == name.text);
        let declared = self.types.get(&name.text);
        let wanted = match (built_in, declared) {
            (Some((_, count)), _) => *count,
            (None, Some(_)) => 0,
            (None, None) => {
                self.report_unknown_type(name, reports);
                return Type::Error;
            }
        };
        if wanted != types.len() {
            let is_built_in = built_in.is_some();
            let error =
                errors::type_arguments(&name.text, ty.span, wanted, types.len(), is_built_in);
            reports.add(error);
            return Type::Error;
        }
        let mut next = || Box::new(types.remove(0));
        match (name.text.as_str(), declared) {
            ("Int", _) => Type::Int,
            ("Float", _) => Type::Float,
            ("Bool", _) => Type::Bool,
            ("String", _) => Type::String,
            ("Unit", _) => Type::Unit,
            ("Array", _) => Type::Array(next()),
            ("Option", _) => Type::Option(next()),
            ("Result", _) => Type::Result(next(), next()),
            (_, Some(&Declared::Struct(id))) => Type::Struct(id),
            (_, Some(&Declared::Enum(id))) => Type::Enum(id),
            _ => {
                reports.join("map", errors::no_maps(ty.span));
                Type::Error
            }
        }
    }

    fn report_unknown_type(&self, name: &ast::Name, reports: &mut Reports) {
        let ast::Name { text, span } = name;
        if self.lost.contains(text) {
            return;
        }
        let is_owner = |owner: &&Enum| owner.variants.iter().any(|v| v.name == *text);
        if let Some(owner) = self.enums.iter().find(is_owner) {
            return reports.join(text, errors::variant_as_type(*span, text, &owner.name));
        }
        let error = errors::unknown_type(*span, text);
        let names =
            (BUILT_IN.iter().map(|(name, _)| *name)).chain(self.types.keys().map(String::as_str));
        let error = match foreign_type(text).or_else(|| similar(text, names)) {
            Some(name) => error.with_fix(
                format!("did you mean `{name}`?"),
                vec![Edit::new(*span, name)],
            ),
            None => error,
        };
        reports.join(text, error);
    }

    /// Finds structs that need another one of themselves to be built.
    ///
    /// This follows the fields from struct to struct. If it comes back to one
    /// that it is still inside of, there is a circle. A list holds the way to
    /// the current struct, instead of recursion, because a program can have
    /// more structs in a row than fit on the call stack.
    fn find_endless_structs(&self, fields_of: &[&[ast::Field]], reports: &mut Reports) {
        let mut is_done = vec![false; self.structs.len()];
        for start in 0..self.structs.len() {
            // Each step is a struct and the number of its next field.
            let mut path = match is_done[start] {
                true => continue,
                false => vec![(start, 0)],
            };
            while let Some((current, next)) = path.last_mut() {
                let current = *current;
                let Some(field) = self.structs[current].fields.get(*next) else {
                    is_done[current] = true;
                    path.pop();
                    continue;
                };
                *next += 1;
                let Type::Struct(StructId(inner)) = field.ty else {
                    continue;
                };
                if let Some(from) = path.iter().position(|(step, _)| *step == inner) {
                    let steps: Vec<(&str, Span)> = (path[from..].iter())
                        .map(|&(step, next)| {
                            let Type::Struct(StructId(inner)) =
                                self.structs[step].fields[next - 1].ty
                            else {
                                unreachable!("the path goes only through fields with structs");
                            };
                            let name = self.structs[inner].name.as_str();
                            (name, fields_of[step][next - 1].ty.span)
                        })
                        .collect();
                    reports.add(errors::contains_itself(&self.structs[inner].name, &steps));
                } else if !is_done[inner] {
                    path.push((inner, 0));
                }
            }
        }
    }
}

/// Reports names that are in a list more than once.
pub(crate) fn report_repeated<'a>(
    what: &str,
    names: impl Iterator<Item = &'a ast::Name>,
    reports: &mut Reports,
) {
    let mut seen: HashMap<&str, Span> = HashMap::new();
    for name in names.filter(|name| !name.is_missing()) {
        match seen.get(name.text.as_str()) {
            Some(&first) => {
                reports.add(errors::declared_twice(what, &name.text, name.span, first));
            }
            None => {
                seen.insert(&name.text, name.span);
            }
        }
    }
}

/// What other languages call our types, if the names are not similar.
fn foreign_type(name: &str) -> Option<&'static str> {
    Some(match name {
        "List" | "Vec" | "Vector" | "ArrayList" | "Slice" => "Array",
        "Dict" | "Dictionary" | "HashMap" => "Map",
        "Str" | "Text" | "Char" | "Character" => "String",
        "Double" | "Number" | "Decimal" | "Real" => "Float",
        "Integer" | "Long" => "Int",
        "Boolean" => "Bool",
        "Void" | "Nothing" => "Unit",
        "Maybe" | "Optional" | "Nullable" => "Option",
        "Either" => "Result",
        _ => return None,
    })
}
