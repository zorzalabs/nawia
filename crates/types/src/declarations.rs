//! The first step: collects what the program declares, so that the order of
//! the declarations doesn't matter.

use std::collections::{HashMap, HashSet};

use nawia_diagnostics::{Diagnostic, Edit, Span};
use nawia_syntax::ast;

use crate::built_in::methods_of;
use crate::notes::What;
use crate::reports::Reports;
use crate::tree::{Enum, Field, Struct, Variant};
use crate::types::BUILT_IN;
use crate::{ConstantId, EnumId, FunctionId, StructId, Type, errors};
use nawia_diagnostics::similar;

/// The only name that several functions can have, one for each type.
pub(crate) const TO_STRING: &str = "to_string";

/// What a name of a type stands for, if the program declares it.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Declared {
    Struct(StructId),
    Enum(EnumId),
}

/// What a name of a value stands for, if the program declares it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Value {
    Function(FunctionId),
    Constant(ConstantId),
}

/// What other code needs to know about a constant.
#[derive(Debug, Clone)]
pub(crate) struct ConstantInfo {
    pub name: String,
    pub span: Span,
    /// `Error` until its value is checked, if no type is written.
    pub ty: Type,
    /// Where the type is written.
    pub ty_span: Option<Span>,
}

/// What other code needs to know about a function.
#[derive(Debug, Clone)]
pub(crate) struct Signature {
    pub name: String,
    pub span: Span,
    /// The parameters, with the place of each type.
    pub params: Vec<Param>,
    pub result: Type,
    /// Where the result type is written.
    pub result_span: Option<Span>,
}

#[derive(Debug, Clone)]
pub(crate) struct Param {
    pub name: String,
    pub span: Span,
    pub ty: Type,
    /// Where the type is written.
    pub ty_span: Span,
}

/// What a variant belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Owner {
    /// `Some` and `None`.
    Option,
    /// `Ok` and `Err`.
    Result,
    /// An enum of the program.
    Enum(EnumId),
}

/// A variant, by its number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct VariantRef {
    pub owner: Owner,
    pub index: usize,
}

/// Everything that is declared outside of functions.
#[derive(Debug, Clone, Default)]
pub(crate) struct Globals {
    pub structs: Vec<Struct>,
    pub enums: Vec<Enum>,
    /// For each type in each variant of each enum, where it is written.
    pub type_spans: Vec<Vec<Vec<Span>>>,
    /// For each name of a variant, all variants that are called like that.
    pub variants: HashMap<String, Vec<VariantRef>>,
    pub functions: Vec<Signature>,
    pub constants: Vec<ConstantInfo>,
    pub values: HashMap<String, Value>,
    types: HashMap<String, Declared>,
    /// Types whose declaration is broken in a way that makes their uses look
    /// wrong too.
    broken: HashSet<String>,
    /// Names in code that the parser couldn't understand. They may have been
    /// meant as declarations, so it is better not to call them unknown.
    pub lost: HashSet<String>,
    /// Names that start with the wrong kind of letter, with the fixed ones.
    /// The parser reports the declaration and fixes the name in it, but other
    /// code still has the name as it was written.
    pub corrected: HashMap<String, String>,
    /// Whether the parser found mistakes. Then a part of the program may be
    /// missing, and it is better not to complain about what isn't there.
    pub is_incomplete: bool,
    /// In an interactive session, how many functions there were before the
    /// current input. Their `to_string`s can be replaced.
    old_functions: usize,
    /// Whether the code comes from an interactive session.
    pub is_session: bool,
    /// In an interactive session, the `var`s outside of functions.
    pub session_variables: HashSet<String>,
}

/// The words in a piece of code.
pub(crate) fn words(source: &str, span: Span) -> impl Iterator<Item = String> {
    let code = source.get(span.start..span.end).unwrap_or("");
    code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .map(str::to_string)
}

impl Globals {
    /// What there is without any declarations.
    pub fn new() -> Self {
        let mut globals = Globals::default();
        for owner in [Owner::Option, Owner::Result] {
            globals.name_variants(owner);
        }
        globals
    }

    /// Adds all declarations of a program. `found` is what the parser has to
    /// say about it.
    pub fn collect(
        &mut self,
        source: &str,
        program: &ast::Program,
        found: &[Diagnostic],
        reports: &mut Reports,
    ) {
        let globals = self;
        globals.is_incomplete = !found.is_empty();
        globals.old_functions = globals.functions.len();
        let first_struct = globals.structs.len();
        let mut structs = first_struct;
        let mut enums = globals.enums.len();
        for diagnostic in found {
            for label in [&diagnostic.main].into_iter().chain(&diagnostic.others) {
                globals.lost.extend(words(source, label.span));
            }
        }
        // First only the names, because the types in a declaration can be
        // declared further down.
        for item in &program.items {
            let (name, declared) = match &item.kind {
                ast::ItemKind::Struct(item) => {
                    globals.structs.push(Struct {
                        name: item.name.text.clone(),
                        span: item.name.span,
                        fields: Vec::new(),
                        to_string: None,
                    });
                    let id = StructId(globals.structs.len() - 1);
                    reports.note(item.name.span, What::Struct(id));
                    (&item.name, Declared::Struct(id))
                }
                ast::ItemKind::Enum(item) => {
                    globals.enums.push(Enum {
                        name: item.name.text.clone(),
                        span: item.name.span,
                        variants: Vec::new(),
                        to_string: None,
                    });
                    let id = EnumId(globals.enums.len() - 1);
                    reports.note(item.name.span, What::Enum(id));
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

        let mut fields_of = Vec::new();
        for item in &program.items {
            match &item.kind {
                ast::ItemKind::Struct(item) => {
                    globals.structs[structs].fields = globals.fields(&item.fields, reports);
                    for (index, field) in item.fields.iter().enumerate() {
                        reports.note(field.name.span, What::Field(StructId(structs), index));
                    }
                    fields_of.push(&item.fields[..]);
                    structs += 1;
                }
                ast::ItemKind::Enum(item) => {
                    globals.enums[enums].variants = globals.variants(&item.variants, reports);
                    let spans = item.variants.iter().map(|variant| {
                        let types = variant.types.iter();
                        types.map(|ty| ty.span).collect()
                    });
                    globals.type_spans.push(spans.collect());
                    let owner = Owner::Enum(EnumId(enums));
                    for (index, variant) in item.variants.iter().enumerate() {
                        reports.note(variant.name.span, What::Variant(owner, index));
                    }
                    globals.name_variants(owner);
                    enums += 1;
                }
                ast::ItemKind::Function(item) => {
                    let id = FunctionId(globals.functions.len());
                    let signature = globals.signature(item, reports);
                    reports.note(item.name.span, What::Function(id));
                    let is_to_string = signature.name == TO_STRING;
                    match is_to_string {
                        true => globals.declare_to_string(id, &signature, reports),
                        false => globals.report_hidden(&signature, reports),
                    }
                    globals.functions.push(signature);
                    // There can be one `to_string` for each type. The name
                    // stands for the first one, and calls look for the right
                    // one on their own.
                    if !is_to_string || globals.function_called(TO_STRING).is_none() {
                        globals.declare_value(source, &item.name, Value::Function(id), reports);
                    }
                }
                ast::ItemKind::Constant(item) => {
                    let id = ConstantId(globals.constants.len());
                    reports.note(item.name.span, What::Constant(id));
                    globals.constants.push(ConstantInfo {
                        name: item.name.text.clone(),
                        span: item.name.span,
                        ty: match &item.ty {
                            Some(ty) => globals.read_type(ty, reports),
                            None => Type::Error,
                        },
                        ty_span: item.ty.as_ref().map(|ty| ty.span),
                    });
                    globals.declare_value(source, &item.name, Value::Constant(id), reports);
                }
            }
        }
        globals.find_endless_structs(first_struct, &fields_of, reports);
    }

    /// Makes room for a new type with the same name. Values of the old one can
    /// still be around, but code can't name it any more.
    pub fn forget_type(&mut self, name: &str) -> bool {
        let old = self.types.remove(name);
        if let Some(Declared::Enum(id)) = old {
            for same in self.variants.values_mut() {
                same.retain(|variant| variant.owner != Owner::Enum(id));
            }
            self.variants.retain(|_, same| !same.is_empty());
        }
        old.is_some()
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

    fn name_variants(&mut self, owner: Owner) {
        let names = self.variant_names(owner).into_iter().map(str::to_string);
        let names: Vec<String> = names.collect();
        for (index, name) in names.into_iter().enumerate() {
            let same = self.variants.entry(name).or_default();
            // A repeated name in one enum is already reported.
            if same.iter().all(|variant| variant.owner != owner) {
                same.push(VariantRef { owner, index });
            }
        }
    }

    /// The names of all variants of an enum, in order.
    pub fn variant_names(&self, owner: Owner) -> Vec<&str> {
        match owner {
            Owner::Option => vec!["Some", "None"],
            Owner::Result => vec!["Ok", "Err"],
            Owner::Enum(id) => {
                let variants = self.enums[id.0].variants.iter();
                variants.map(|variant| variant.name.as_str()).collect()
            }
        }
    }

    pub fn owner_name(&self, owner: Owner) -> &str {
        match owner {
            Owner::Option => "Option",
            Owner::Result => "Result",
            Owner::Enum(id) => &self.enums[id.0].name,
        }
    }

    /// Where a variant is declared, if the program does that.
    pub fn variant_span(&self, variant: VariantRef) -> Option<Span> {
        match variant.owner {
            Owner::Enum(id) => Some(self.enums[id.0].variants[variant.index].span),
            _ => None,
        }
    }

    pub fn struct_names(&self) -> impl Iterator<Item = &str> {
        self.structs.iter().map(|item| item.name.as_str())
    }

    fn signature(&self, item: &ast::Function, reports: &mut Reports) -> Signature {
        let names = item.params.iter().map(|param| &param.name);
        report_repeated("parameters", names, reports);
        let params = item.params.iter().map(|param| Param {
            name: param.name.text.clone(),
            span: param.name.span,
            ty: self.read_type(&param.ty, reports),
            ty_span: param.ty.span,
        });
        let params = params.collect();
        Signature {
            name: item.name.text.clone(),
            span: item.name.span,
            params,
            result: match &item.result {
                Some(result) => self.read_type(result, reports),
                None => Type::Unit,
            },
            result_span: item.result.as_ref().map(|result| result.span),
        }
    }

    /// After a dot, built-in methods come before functions. A function that
    /// could never be called like that is most likely a surprise.
    fn report_hidden(&self, signature: &Signature, reports: &mut Reports) {
        if let Some(first) = signature.params.first()
            && !self.has_error(&first.ty)
            && methods_of(&first.ty).any(|info| info.name == signature.name)
        {
            let ty = self.show(&first.ty);
            reports.add(errors::hidden(&signature.name, signature.span, &ty));
        }
    }

    /// Structs and enums have a `to_string`, but a program can write its own.
    fn declare_to_string(&mut self, id: FunctionId, signature: &Signature, reports: &mut Reports) {
        let Some(first) = signature.params.first() else {
            return reports.add(errors::wrong_to_string(signature.span, None));
        };
        if !matches!(first.ty, Type::Struct(_) | Type::Enum(_)) {
            return self.report_hidden(signature, reports);
        }
        let ty = self.show(&first.ty);
        if signature.params.len() > 1 {
            let last = signature.params[signature.params.len() - 1].ty_span;
            let span = signature.params[1].span.to(last);
            return reports.add(errors::wrong_to_string(span, Some(&ty)));
        }
        match signature.result {
            Type::String => {}
            Type::Error => return,
            _ => {
                let span = signature.result_span.unwrap_or(signature.span);
                return reports.add(errors::wrong_to_string(span, Some(&ty)));
            }
        }
        let other = self.own_to_string(&first.ty);
        if let Some(other) = other.filter(|other| other.0 >= self.old_functions) {
            let other = self.functions[other.0].span;
            return reports.add(errors::two_to_strings(signature.span, &ty, other));
        }
        match first.ty {
            Type::Struct(of) => self.structs[of.0].to_string = Some(id),
            Type::Enum(of) => self.enums[of.0].to_string = Some(id),
            _ => {}
        }
    }

    /// The `to_string` that the program declares for this type.
    pub fn own_to_string(&self, ty: &Type) -> Option<FunctionId> {
        match ty {
            Type::Struct(id) => self.structs[id.0].to_string,
            Type::Enum(id) => self.enums[id.0].to_string,
            _ => None,
        }
    }

    /// All types for which the program declares a `to_string`.
    pub fn own_to_strings(&self) -> impl Iterator<Item = FunctionId> {
        let structs = self.structs.iter().filter_map(|item| item.to_string);
        structs.chain(self.enums.iter().filter_map(|item| item.to_string))
    }

    fn declare_value(
        &mut self,
        source: &str,
        name: &ast::Name,
        value: Value,
        reports: &mut Reports,
    ) {
        if name.is_missing() {
            return;
        }
        let written = &source[name.span.start..name.span.end];
        if written != name.text {
            self.corrected
                .insert(written.to_string(), name.text.clone());
        }
        if let Some(first) = self.values.get(&name.text) {
            let (what, first) = match (*first, value) {
                (Value::Function(id), Value::Function(_)) => {
                    ("functions", self.functions[id.0].span)
                }
                (Value::Constant(id), Value::Constant(_)) => {
                    ("constants", self.constants[id.0].span)
                }
                (Value::Function(id), _) => ("declarations", self.functions[id.0].span),
                (Value::Constant(id), _) => ("declarations", self.constants[id.0].span),
            };
            let error = errors::declared_twice(what, &name.text, name.span, first);
            return reports.add(error);
        }
        self.values.insert(name.text.clone(), value);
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
        reports.note(
            name.span,
            match (built_in, declared) {
                (Some((known, _)), _) => What::BuiltInType(known),
                (None, Some(&Declared::Struct(id))) => What::Struct(id),
                (None, Some(&Declared::Enum(id))) => What::Enum(id),
                (None, None) => unreachable!("an unknown type is reported above"),
            },
        );
        match (name.text.as_str(), declared) {
            ("Int", _) => Type::Int,
            ("Float", _) => Type::Float,
            ("Bool", _) => Type::Bool,
            ("String", _) => Type::String,
            ("Unit", _) => Type::Unit,
            ("Array", _) => Type::Array(next()),
            ("Option", _) => Type::Option(next()),
            ("Result", _) => Type::Result(next(), next()),
            ("Map" | "MapEntry", _) => {
                let (key, value) = (next(), next());
                if !key.is_key() && !self.has_error(&key) {
                    let span = args.first().map_or(ty.span, |key| key.span);
                    let one = self.one(&key);
                    reports.join(format!("key {one}"), errors::bad_key(span, &one));
                    return Type::Error;
                }
                match name.text.as_str() {
                    "Map" => Type::Map(key, value),
                    _ => Type::MapEntry(key, value),
                }
            }
            (_, Some(&Declared::Struct(id))) => Type::Struct(id),
            (_, Some(&Declared::Enum(id))) => Type::Enum(id),
            _ => unreachable!("these are all the types with a name"),
        }
    }

    /// Whether a value of this type can have a function somewhere inside.
    pub fn has_function(&self, ty: &Type) -> bool {
        self.finds_function(ty, |_| false)
    }

    /// Whether a value of this type can become text. If the program has its own
    /// `to_string` for a part, it doesn't matter what is in there.
    pub fn can_print(&self, ty: &Type) -> bool {
        !self.finds_function(ty, |ty| self.own_to_string(ty).is_some())
    }

    /// Looks for a function in a type, but not in the parts to skip.
    fn finds_function(&self, ty: &Type, skips: impl Fn(&Type) -> bool) -> bool {
        // The list is there instead of recursion, because types can contain
        // each other, and can be many steps deep.
        let mut todo = vec![ty];
        let mut structs = HashSet::new();
        let mut enums = HashSet::new();
        while let Some(ty) = todo.pop() {
            match ty {
                Type::Function(..) => return true,
                _ if skips(ty) => {}
                Type::Struct(id) if structs.insert(*id) => {
                    todo.extend(self.structs[id.0].fields.iter().map(|field| &field.ty));
                }
                Type::Enum(id) if enums.insert(*id) => {
                    let variants = self.enums[id.0].variants.iter();
                    todo.extend(variants.flat_map(|variant| &variant.types));
                }
                _ => todo.extend(ty.parts()),
            }
        }
        false
    }

    /// Whether a part of the type was not understood.
    fn has_error(&self, ty: &Type) -> bool {
        *ty == Type::Error || ty.parts().iter().any(|part| self.has_error(part))
    }

    /// The name of a type, the way a program writes it.
    pub fn show(&self, ty: &Type) -> String {
        match ty {
            Type::Int => "Int".to_string(),
            Type::Float => "Float".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::String => "String".to_string(),
            Type::Unit => "Unit".to_string(),
            Type::Array(item) => format!("Array<{}>", self.show(item)),
            Type::Option(value) => format!("Option<{}>", self.show(value)),
            Type::Result(value, error) => {
                format!("Result<{}, {}>", self.show(value), self.show(error))
            }
            Type::Map(key, value) => format!("Map<{}, {}>", self.show(key), self.show(value)),
            Type::MapEntry(key, value) => {
                format!("MapEntry<{}, {}>", self.show(key), self.show(value))
            }
            Type::Function(params, result) => {
                let params: Vec<String> = params.iter().map(|param| self.show(param)).collect();
                let start = format!("fn({})", params.join(", "));
                match **result {
                    Type::Unit => start,
                    _ => format!("{start} -> {}", self.show(result)),
                }
            }
            Type::Struct(id) => self.structs[id.0].name.clone(),
            Type::Enum(id) => self.enums[id.0].name.clone(),
            Type::Never | Type::Unknown(_) | Type::Error => "_".to_string(),
        }
    }

    /// A value of this type in a sentence: `an Int`, `a Point`, `()`.
    pub fn one(&self, ty: &Type) -> String {
        if *ty == Type::Unit {
            return "`()`".to_string();
        }
        let name = self.show(ty);
        match (ty, name.starts_with(['A', 'E', 'I', 'O', 'U'])) {
            (Type::Function(..), _) => format!("a function `{name}`"),
            (_, true) => format!("an {name}"),
            (_, false) => format!("a {name}"),
        }
    }

    pub fn function_called(&self, name: &str) -> Option<FunctionId> {
        match self.values.get(name) {
            Some(Value::Function(id)) => Some(*id),
            _ => None,
        }
    }

    pub fn is_constant(&self, name: &str) -> bool {
        matches!(self.values.get(name), Some(Value::Constant(_)))
    }

    pub fn type_called(&self, name: &str) -> Option<Declared> {
        self.types.get(name).copied()
    }

    pub fn report_unknown_type(&self, name: &ast::Name, reports: &mut Reports) {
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
    ///
    /// The structs before `first` are fine already. `fields_of` has only those
    /// from there on.
    fn find_endless_structs(
        &self,
        first: usize,
        fields_of: &[&[ast::Field]],
        reports: &mut Reports,
    ) {
        let mut is_done = vec![false; self.structs.len()];
        is_done[..first].fill(true);
        for start in first..self.structs.len() {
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
                            (name, fields_of[step - first][next - 1].ty.span)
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
