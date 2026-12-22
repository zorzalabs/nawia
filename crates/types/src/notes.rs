//! What an editor wants to know about a program: what each name stands for,
//! and what could be written at the cursor.
//!
//! A program in an editor is broken most of the time, because somebody is
//! typing it. So these notes don't come from the typed tree, which only a
//! correct program has. The checker writes them down on its way, whenever it
//! finds out what a name means.

use nawia_diagnostics::{Diagnostic, Span};
use nawia_syntax::ast::{self, TypeKind};

use crate::built_in::{MethodInfo, methods_of, written_type};
use crate::declarations::Globals;
pub use crate::declarations::Owner;
use crate::infer::Unknowns;
use crate::tree::{Enum, Struct};
use crate::{BuiltIn, ConstantId, EnumId, FunctionId, METHODS, Method, StructId, Type};

/// A name that no program has. An editor puts it where the cursor is, and
/// checks that text. When the checker comes to the name, it writes down what
/// could stand there: see [`Cursor`].
///
/// The checker knows best which variables can be seen from a place, and what
/// the type of the value before a dot is. This way an editor doesn't have to
/// work that out a second time, in its own way.
pub const CURSOR: &str = "cursor__nawia__";

/// A name in the code, and what it stands for.
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    /// Where the name is.
    pub span: Span,
    /// What it stands for.
    pub what: What,
}

/// The things that a name can stand for.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// A variable, a parameter, or a name in a pattern.
    Variable(Variable),
    /// A function of the program.
    Function(FunctionId),
    /// A `let` outside of functions.
    Constant(ConstantId),
    /// A struct.
    Struct(StructId),
    /// An enum.
    Enum(EnumId),
    /// A variant, by its number in its enum.
    Variant(Owner, usize),
    /// A field of a struct, by its number.
    Field(StructId, usize),
    /// `key` (0) or `value` (1) of a `MapEntry`, which has this type.
    EntryPart(Type, usize),
    /// A method of the library, and the type of the value before the dot.
    Method(Method, Type),
    /// A function that every program has.
    BuiltIn(BuiltIn),
    /// The constant `pi`.
    Pi,
    /// A type that every program has, such as `Int`.
    BuiltInType(&'static str),
}

/// A variable, a parameter, or a name in a pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    /// What it is called.
    pub name: String,
    /// Where it is declared.
    pub declared: Span,
    /// Its type. `Error` if the checker couldn't find out.
    pub ty: Type,
    /// How it came to be.
    pub kind: VariableKind,
}

/// How a variable came to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableKind {
    /// `let`
    Let,
    /// `var`
    Var,
    /// A parameter of a function or closure.
    Param,
    /// A name between `for` and `in`.
    Loop,
    /// A name in a pattern of a `match`.
    Pattern,
}

/// What can be written where the [`CURSOR`] stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Cursor {
    /// It stands after a dot.
    AfterDot {
        /// The type of the value before the dot.
        ty: Type,
        /// Where the value before the dot is.
        base: Span,
    },
    /// It stands where a name can be, and these variables can be seen from
    /// there. A name that hides another one is in the list only once.
    Name(Vec<Variable>),
}

/// The notes of the checker while it works.
#[derive(Debug, Clone, Default)]
pub(crate) struct Notes {
    pub uses: Vec<Use>,
    pub cursor: Option<Cursor>,
}

impl Notes {
    /// Fills in the types that were worked out after a note was written. A
    /// function has its own unknown types, so this has to happen before the
    /// next one starts. `first` is the first note of the function.
    pub fn settle(&mut self, first: usize, with_cursor: bool, unknowns: &Unknowns) {
        let settle = |ty: &mut Type| *ty = known(unknowns.fill(ty));
        for note in &mut self.uses[first..] {
            match &mut note.what {
                What::Variable(variable) => settle(&mut variable.ty),
                What::EntryPart(ty, _) | What::Method(_, ty) => settle(ty),
                _ => {}
            }
        }
        match &mut self.cursor {
            Some(Cursor::AfterDot { ty, .. }) if with_cursor => settle(ty),
            Some(Cursor::Name(variables)) if with_cursor => {
                variables
                    .iter_mut()
                    .for_each(|variable| settle(&mut variable.ty));
            }
            _ => {}
        }
    }
}

/// The type with `Error` for each part that nothing decided.
fn known(ty: Type) -> Type {
    let part = |ty: Box<Type>| Box::new(known(*ty));
    match ty {
        Type::Unknown(_) => Type::Error,
        Type::Array(item) => Type::Array(part(item)),
        Type::Option(value) => Type::Option(part(value)),
        Type::Map(key, value) => Type::Map(part(key), part(value)),
        Type::MapEntry(key, value) => Type::MapEntry(part(key), part(value)),
        Type::Result(value, error) => Type::Result(part(value), part(error)),
        Type::Function(params, result) => {
            Type::Function(params.into_iter().map(known).collect(), part(result))
        }
        other => other,
    }
}

/// A function of the program, for an editor.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionNote {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// The names and the types of the parameters.
    pub params: Vec<(String, Type)>,
    /// The type of the result.
    pub result: Type,
}

/// A `let` outside of functions, for an editor.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstantNote {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// Its type.
    pub ty: Type,
}

/// What the checker knows about a program, broken or not.
#[derive(Debug, Clone)]
pub struct Analysis {
    /// What is wrong, as [`check`](crate::check) reports it.
    pub diagnostics: Vec<Diagnostic>,
    /// Every name whose meaning the checker found, in the order of the file.
    /// A declaration counts as a use of itself.
    pub uses: Vec<Use>,
    /// What can be written at the [`CURSOR`], if the source has one and the
    /// checker came across it.
    pub cursor: Option<Cursor>,
    /// The functions, by their numbers.
    pub functions: Vec<FunctionNote>,
    /// The constants, by their numbers.
    pub constants: Vec<ConstantNote>,
    globals: Globals,
}

impl Analysis {
    pub(crate) fn new(diagnostics: Vec<Diagnostic>, notes: Notes, globals: Globals) -> Self {
        let Notes { mut uses, cursor } = notes;
        uses.sort_by_key(|note| (note.span.start, note.span.end));
        uses.dedup();
        let functions = (globals.functions.iter())
            .map(|function| FunctionNote {
                name: function.name.clone(),
                span: function.span,
                params: (function.params.iter())
                    .map(|param| (param.name.clone(), param.ty.clone()))
                    .collect(),
                result: function.result.clone(),
            })
            .collect();
        let constants = (globals.constants.iter())
            .map(|constant| ConstantNote {
                name: constant.name.clone(),
                span: constant.span,
                ty: constant.ty.clone(),
            })
            .collect();
        Analysis {
            diagnostics,
            uses,
            cursor,
            functions,
            constants,
            globals,
        }
    }

    /// The name at this place of the source, and what it stands for. A place
    /// right behind a name counts, because that is where a cursor often is.
    pub fn at(&self, offset: usize) -> Option<&Use> {
        let touching = || {
            let touches = |note: &&Use| note.span.start <= offset && offset <= note.span.end;
            self.uses.iter().filter(touches)
        };
        // Between two names that touch, the one that starts here is under
        // the cursor.
        (touching().find(|note| offset < note.span.end)).or_else(|| touching().next())
    }

    /// The structs, by their numbers.
    pub fn structs(&self) -> &[Struct] {
        &self.globals.structs
    }

    /// The enums, by their numbers.
    pub fn enums(&self) -> &[Enum] {
        &self.globals.enums
    }

    /// The name of a type, the way a program writes it. A part that is not
    /// known is shown as `_`.
    pub fn show(&self, ty: &Type) -> String {
        self.globals.show(ty)
    }

    /// The first line of a function: `fn area(shape: Shape) -> Float`.
    pub fn signature(&self, id: FunctionId) -> String {
        let function = &self.functions[id.0];
        let params: Vec<String> = (function.params.iter())
            .map(|(name, ty)| format!("{name}: {}", self.show(ty)))
            .collect();
        let start = format!("fn {}({})", function.name, params.join(", "));
        match function.result {
            Type::Unit => start,
            _ => format!("{start} -> {}", self.show(&function.result)),
        }
    }

    /// The enum that a variant belongs to, the variant's name, the types of
    /// the values in it, and where the program declares it.
    pub fn variant(&self, owner: Owner, index: usize) -> (&str, &str, Vec<String>, Option<Span>) {
        let of = self.globals.owner_name(owner);
        match owner {
            Owner::Option => match index {
                0 => (of, "Some", vec!["T".to_string()], None),
                _ => (of, "None", Vec::new(), None),
            },
            Owner::Result => match index {
                0 => (of, "Ok", vec!["T".to_string()], None),
                _ => (of, "Err", vec!["E".to_string()], None),
            },
            Owner::Enum(id) => {
                let variant = &self.globals.enums[id.0].variants[index];
                let types = variant.types.iter().map(|ty| self.show(ty)).collect();
                (of, &variant.name, types, Some(variant.span))
            }
        }
    }

    /// The enum with this name, if it has variants that can be written
    /// after `Name.`: one of the program, `Option` or `Result`.
    pub fn enum_called(&self, name: &str) -> Option<Owner> {
        let mut enums = self.globals.enums.iter();
        if let Some(index) = enums.position(|item| item.name == name) {
            return Some(Owner::Enum(EnumId(index)));
        }
        match name {
            "Option" => Some(Owner::Option),
            "Result" => Some(Owner::Result),
            _ => None,
        }
    }

    /// How many variants an enum has.
    pub fn variant_count(&self, owner: Owner) -> usize {
        self.globals.variant_names(owner).len()
    }

    /// The facts about a method of the library.
    pub fn method(&self, method: Method) -> &'static MethodInfo {
        (METHODS.iter())
            .find(|info| info.method == method)
            .expect("every method is in the table")
    }

    /// The methods of the library that a value of this type has.
    pub fn methods_of(&self, ty: &Type) -> Vec<&'static MethodInfo> {
        match ty {
            Type::Error | Type::Never | Type::Unknown(_) => Vec::new(),
            _ => methods_of(ty).collect(),
        }
    }

    /// The type of a method for a value of this type: `fn(Int) -> Option<T>`
    /// with the real type in the place of `T`. The letters for types that
    /// the caller chooses stay.
    pub fn method_type(&self, method: Method, on: &Type) -> String {
        let letters = match on {
            Type::Map(..) => ["K", "V"],
            _ => ["T", "E"],
        };
        let parts: Vec<(&str, String)> = (letters.into_iter())
            .zip(on.parts().into_iter().map(|part| self.show(part)))
            .collect();
        written(&written_type(self.method(method).signature), &parts)
    }

    /// Whether a value of this type can stand before the dot in a call of
    /// this function, as its first parameter.
    pub fn takes_first(&self, function: FunctionId, ty: &Type) -> bool {
        if matches!(ty, Type::Error | Type::Never | Type::Unknown(_)) {
            return false;
        }
        let first = self.functions[function.0].params.first();
        first.is_some_and(|(_, first)| Unknowns::default().could_be(ty, first))
    }

    /// Whether the name stands for this function in a call. Only one of the
    /// functions that are called `to_string`, or that share a name by
    /// mistake, can be called by its name.
    pub fn is_called(&self, id: FunctionId) -> bool {
        self.globals.function_called(&self.functions[id.0].name) == Some(id)
    }
}

/// A type the way it is written, with types in the place of some letters.
fn written(ty: &ast::Type, letters: &[(&str, String)]) -> String {
    let list = |types: &[ast::Type]| {
        let types: Vec<String> = types.iter().map(|ty| written(ty, letters)).collect();
        types.join(", ")
    };
    match &ty.kind {
        TypeKind::Named { name, args } => {
            match letters.iter().find(|(letter, _)| *letter == name.text) {
                Some((_, ty)) => ty.clone(),
                None if args.is_empty() => name.text.clone(),
                None => format!("{}<{}>", name.text, list(args)),
            }
        }
        TypeKind::Function { params, result } => match result {
            Some(result) => format!("fn({}) -> {}", list(params), written(result, letters)),
            None => format!("fn({})", list(params)),
        },
        TypeKind::Error => "_".to_string(),
    }
}
