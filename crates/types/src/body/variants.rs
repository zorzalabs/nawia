//! Variants of enums as values. `Option` and `Result` work like enums.

use nawia_diagnostics::{Edit, Span};
use nawia_syntax::ast::{self, Name};

use super::calls::Callee;
use super::{Body, Want, Why};
use crate::declarations::{Declared, Owner, VariantRef};
use crate::infer::Origin;
use crate::notes::What;
use crate::tree::{Expr, ExprKind};
use crate::{Type, errors};
use nawia_diagnostics::similar;

/// What other languages call our variants.
fn foreign_variant(name: &str) -> Option<&'static str> {
    Some(match name {
        "True" => "true",
        "False" => "false",
        "Null" | "Nil" | "Nothing" | "NULL" => "None",
        "Just" => "Some",
        "Error" | "Failure" | "Left" => "Err",
        "Success" | "Right" => "Ok",
        _ => return None,
    })
}

impl Body<'_> {
    /// A variant without `( )` after it.
    pub(super) fn variant(
        &mut self,
        enum_name: Option<&Name>,
        name: &Name,
        want: Option<&Want>,
        span: Span,
    ) -> Expr {
        if enum_name.is_none()
            && let Some(value) = self.misnamed(name)
        {
            return value;
        }
        let Some(variant) = self.find_variant(enum_name, name, want) else {
            return self.error(span);
        };
        self.note_variant(enum_name, name, variant);
        let (params, result) = self.variant_types(variant, want, span);
        let params: Vec<Type> = params.into_iter().map(|param| param.ty).collect();
        let (kind, ty) = match params.is_empty() {
            true => {
                let (index, values) = (variant.index, Vec::new());
                (ExprKind::Variant { index, values }, result)
            }
            // `numbers.map(Number)`
            false => (
                ExprKind::VariantFunction(variant.index),
                Type::Function(params, Box::new(result)),
            ),
        };
        Expr { kind, ty, span }
    }

    /// `Circle(a, b)`
    pub(super) fn variant_call(
        &mut self,
        callee: (Option<&Name>, &Name, Span),
        args: &[ast::Expr],
        want: Option<&Want>,
        span: Span,
    ) -> Expr {
        let (enum_name, name, callee_span) = callee;
        if enum_name.is_none()
            && let Some(value) = self.misnamed(name)
        {
            return self.call_value(value, args, span);
        }
        let Some(variant) = self.find_variant(enum_name, name, want) else {
            return self.broken_call(args, span);
        };
        self.note_variant(enum_name, name, variant);
        let (params, ty) = self.variant_types(variant, want, span);
        if params.is_empty() && args.is_empty() {
            let parentheses = Span::new(callee_span.end, span.end);
            self.reports
                .add(errors::empty_variant(&name.text, parentheses));
        }
        let callee = Callee {
            name: format!("`{}`", name.text),
            declared: self.globals.variant_span(variant),
            params: Vec::new(),
        };
        let values = self.args(&callee, &params, 0, args, span);
        Expr {
            kind: ExprKind::Variant {
                index: variant.index,
                values,
            },
            ty,
            span,
        }
    }

    /// Takes note of what the names of a variant stand for, for an editor.
    pub(super) fn note_variant(
        &mut self,
        enum_name: Option<&Name>,
        name: &Name,
        variant: VariantRef,
    ) {
        self.note(name.span, What::Variant(variant.owner, variant.index));
        if let Some(enum_name) = enum_name {
            let what = match variant.owner {
                Owner::Option => What::BuiltInType("Option"),
                Owner::Result => What::BuiltInType("Result"),
                Owner::Enum(id) => What::Enum(id),
            };
            self.note(enum_name.span, what);
        }
    }

    /// A function or variable that the program declares with a capital letter.
    /// That is reported already, so uses of it must not look wrong.
    fn misnamed(&mut self, name: &Name) -> Option<Expr> {
        if self.find_variable(&name.text).is_some() {
            return Some(self.name(&name.text, name.span));
        }
        let globals = self.globals;
        let fixed = globals.corrected.get(&name.text)?;
        let is_variant = globals.variants.contains_key(&name.text);
        (!is_variant).then(|| self.name(fixed, name.span))
    }

    /// The types of the values in a variant, and the type that it belongs to.
    fn variant_types(
        &mut self,
        variant: VariantRef,
        want: Option<&Want>,
        span: Span,
    ) -> (Vec<Want>, Type) {
        // What the context needs also decides what has to be inside.
        let wanted = want.map(|want| (self.look(&want.ty), want.why.clone()));
        let general = |text: &str| Why::general(text);
        match variant.owner {
            Owner::Option => {
                let (value, why) = match wanted {
                    Some((Type::Option(value), why)) => (*value, why),
                    _ => (
                        self.unknowns.fresh(Origin::Value, span),
                        general("The type of the value decides the type of the Option."),
                    ),
                };
                let ty = Type::Option(Box::new(value.clone()));
                match variant.index {
                    0 => (vec![Want { ty: value, why }], ty),
                    _ => (Vec::new(), ty),
                }
            }
            Owner::Result => {
                let (value, error, why) = match wanted {
                    Some((Type::Result(value, error), why)) => (*value, *error, why),
                    _ => {
                        // The other half is what can stay unknown.
                        let (of_value, of_error) = match variant.index {
                            0 => (Origin::Other, Origin::ErrorOfOk),
                            _ => (Origin::ValueOfErr, Origin::Other),
                        };
                        (
                            self.unknowns.fresh(of_value, span),
                            self.unknowns.fresh(of_error, span),
                            general("The type of the value decides the type of the Result."),
                        )
                    }
                };
                let ty = Type::Result(Box::new(value.clone()), Box::new(error.clone()));
                let inside = match variant.index {
                    0 => value,
                    _ => error,
                };
                (vec![Want { ty: inside, why }], ty)
            }
            Owner::Enum(id) => {
                let globals = self.globals;
                let declared = &globals.enums[id.0].variants[variant.index];
                let spans = &globals.type_spans[id.0][variant.index];
                let params = (declared.types.iter().zip(spans))
                    .map(|(ty, &span)| {
                        let one = globals.one(ty);
                        Want {
                            ty: ty.clone(),
                            why: Why::new(span, format!("`{}` holds {one} here", declared.name)),
                        }
                    })
                    .collect();
                (params, Type::Enum(id))
            }
        }
    }

    /// Finds out which variant a name means, or reports that there is none.
    pub(super) fn find_variant(
        &mut self,
        enum_name: Option<&Name>,
        name: &Name,
        want: Option<&Want>,
    ) -> Option<VariantRef> {
        if name.is_missing() || enum_name.is_some_and(Name::is_missing) {
            return None;
        }
        let globals = self.globals;
        if let Some(enum_name) = enum_name {
            return self.full_variant(enum_name, name);
        }
        match globals.variants.get(&name.text).map(Vec::as_slice) {
            Some([only]) => Some(*only),
            Some(several) => {
                let wanted = want.map(|want| self.look(&want.ty));
                self.report_several(name, several, wanted.as_ref());
                None
            }
            None => {
                self.report_unknown_variant(name);
                None
            }
        }
    }

    /// `Shape.Circle`
    fn full_variant(&mut self, enum_name: &Name, name: &Name) -> Option<VariantRef> {
        let globals = self.globals;
        let owner = match (
            enum_name.text.as_str(),
            globals.type_called(&enum_name.text),
        ) {
            ("Option", _) => Owner::Option,
            ("Result", _) => Owner::Result,
            (_, Some(Declared::Enum(id))) => Owner::Enum(id),
            (_, Some(Declared::Struct(_))) => {
                let error = errors::struct_has_no_variants(enum_name.span, &enum_name.text);
                self.reports.add(error);
                return None;
            }
            (_, None) => {
                globals.report_unknown_type(enum_name, &mut self.reports);
                return None;
            }
        };
        let names = globals.variant_names(owner);
        if let Some(index) = names.iter().position(|known| *known == name.text) {
            return Some(VariantRef { owner, index });
        }
        self.report_no_such_variant(name, owner);
        None
    }

    /// The enum is known, but it has no variant with this name.
    pub(super) fn report_no_such_variant(&mut self, name: &Name, owner: Owner) {
        let globals = self.globals;
        let of = globals.owner_name(owner);
        let names = globals.variant_names(owner);
        let mut error = errors::no_such_variant(name.span, &name.text, of);
        if let Some(better) = similar(&name.text, names.iter().copied()) {
            error = errors::did_you_mean(error, name.span, better);
        } else if !names.is_empty() {
            let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
            error = error.with_help(format!("it has {}", errors::listed(&names)));
        }
        self.reports.join(format!("{of}.{}", name.text), error);
    }

    fn report_several(&mut self, name: &Name, several: &[VariantRef], wanted: Option<&Type>) {
        let globals = self.globals;
        let full =
            |variant: &VariantRef| format!("{}.{}", globals.owner_name(variant.owner), name.text);
        let full_names: Vec<String> = several
            .iter()
            .map(|variant| format!("`{}`", full(variant)))
            .collect();
        let mut error = errors::several_variants(name.span, &name.text, several.len());
        for &variant in several {
            if let Some(span) = globals.variant_span(variant) {
                let text = format!("this is `{}`", full(&variant));
                error = error.with_label(span, text);
            }
        }
        let meant = several
            .iter()
            .find(|variant| match (variant.owner, wanted) {
                (Owner::Option, Some(Type::Option(_)))
                | (Owner::Result, Some(Type::Result(..))) => true,
                (Owner::Enum(id), Some(Type::Enum(wanted))) => id == *wanted,
                _ => false,
            });
        self.reports.add(match meant {
            Some(meant) => error.with_fix(
                "write the full name",
                vec![Edit::new(name.span, full(meant))],
            ),
            None => error.with_help(format!("write the full name: {}", full_names.join(" or "))),
        });
    }

    fn report_unknown_variant(&mut self, name: &Name) {
        let globals = self.globals;
        let text = name.text.as_str();
        if globals.lost.contains(text) || self.lost.contains(text) {
            return;
        }
        let mut error = errors::unknown_variant(name.span, text);
        match globals.type_called(text) {
            Some(Declared::Struct(id)) => {
                let fields: Vec<String> = (globals.structs[id.0].fields.iter())
                    .map(|field| format!("{}: ...", field.name))
                    .collect();
                error = errors::type_as_value(name.span, text, "struct");
                error = error.with_help(format!(
                    "to build one, write `{text} {{ {} }}`",
                    fields.join(", ")
                ));
            }
            Some(Declared::Enum(id)) => {
                let names: Vec<String> = (globals.variant_names(Owner::Enum(id)).iter())
                    .map(|name| format!("`{name}`"))
                    .collect();
                error = errors::type_as_value(name.span, text, "enum");
                error = error.with_help(format!("use one of its variants: {}", names.join(", ")));
            }
            None => {
                let names = globals.variants.keys().map(String::as_str);
                let types = globals.struct_names();
                let values = globals.values.keys().map(String::as_str);
                let better = foreign_variant(text)
                    .or_else(|| similar(text, names))
                    .or_else(|| similar(text, types.chain(values)));
                if let Some(better) = better {
                    error = errors::did_you_mean(error, name.span, better);
                }
            }
        }
        self.reports.join(text, error);
    }
}
