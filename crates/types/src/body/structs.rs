//! Struct literals and fields.

use nawia_diagnostics::{Edit, Span};
use nawia_syntax::ast::{self, Name};

use super::{Body, Decider, Want, Why};
use crate::built_in::methods_of;
use crate::declarations::Declared;
use crate::notes::What;
use crate::tree::{Expr, ExprKind, StepKind};
use crate::{StructId, Type, errors};
use nawia_diagnostics::similar;

impl Body<'_> {
    /// `Point { x: 1.0, y: 2.0 }`
    pub(super) fn struct_literal(
        &mut self,
        name: &Name,
        fields: &[(Name, ast::Expr)],
        span: Span,
    ) -> Expr {
        let is_entry = name.text == "MapEntry" && self.globals.type_called(&name.text).is_none();
        let id = match is_entry {
            true => {
                self.reports.add(errors::entry_literal(name.span));
                None
            }
            false => self.struct_called(name),
        };
        let Some(id) = id else {
            for (_, value) in fields {
                self.expr(value, None);
            }
            return self.error(span);
        };
        let globals = self.globals;
        let declared = &globals.structs[id.0];
        let mut values: Vec<(usize, Expr)> = Vec::new();
        let mut first_spans: Vec<Option<Span>> = vec![None; declared.fields.len()];
        // Whether a field is broken in a way that the parser or an error here
        // already explains. Then a missing one is probably the same mistake.
        let mut is_explained = false;
        for (field, value) in fields {
            let index = (declared.fields.iter()).position(|known| known.name == field.text);
            let Some(index) = index else {
                is_explained = true;
                self.expr(value, None);
                if !field.is_missing() {
                    let unused = |name: &&str| !fields.iter().any(|(field, _)| field.text == *name);
                    let names = declared.fields.iter().map(|field| field.name.as_str());
                    self.report_unknown_field(
                        field,
                        Type::Struct(id),
                        names.filter(unused).collect(),
                    );
                }
                continue;
            };
            if let Some(first) = first_spans[index] {
                self.expr(value, None);
                let error = errors::field_twice(&field.text, field.span, first);
                self.reports.add(error);
                continue;
            }
            first_spans[index] = Some(field.span);
            self.note(field.span, What::Field(id, index));
            let known = &declared.fields[index];
            let text = format!("`{}` is {}", known.name, globals.one(&known.ty));
            let want = Want {
                ty: known.ty.clone(),
                why: Why::new(known.span, text).decided_by(Decider::Field {
                    name: known.name.clone(),
                    of: declared.name.clone(),
                    ty: known.ty.clone(),
                }),
            };
            values.push((index, self.expr(value, Some(&want))));
        }
        let missing: Vec<&str> = (declared.fields.iter().zip(&first_spans))
            .filter(|(field, span)| span.is_none() && !field.name.is_empty())
            .map(|(field, _)| field.name.as_str())
            .collect();
        // A literal without any fields is reported by the parser.
        if !missing.is_empty() && !is_explained && !fields.is_empty() {
            let error = errors::missing_fields(&declared.name, name.span, &missing);
            self.reports
                .add(error.with_label(declared.span, "it is declared here"));
        }
        Expr {
            kind: ExprKind::Struct(values),
            ty: Type::Struct(id),
            span,
        }
    }

    /// Finds the struct for a literal or a pattern.
    pub(super) fn struct_called(&mut self, name: &Name) -> Option<StructId> {
        if name.is_missing() {
            return None;
        }
        match self.globals.type_called(&name.text) {
            Some(Declared::Struct(id)) => {
                self.note(name.span, What::Struct(id));
                Some(id)
            }
            Some(Declared::Enum(id)) => {
                self.note(name.span, What::Enum(id));
                self.reports
                    .add(errors::not_a_struct(name.span, &name.text));
                None
            }
            None => {
                self.globals.report_unknown_type(name, &mut self.reports);
                None
            }
        }
    }

    /// `value.name` without a call.
    pub(super) fn field(&mut self, base: &ast::Expr, name: &Name, span: Span) -> Expr {
        let base = self.expr(base, None);
        if self.cursor_after_dot(&name.text, &base.ty, base.span) {
            return self.error(span);
        }
        match self.find_field(&base.ty, name) {
            Some((index, ty)) => Expr {
                kind: ExprKind::Field {
                    base: Box::new(base),
                    index,
                },
                ty,
                span,
            },
            None => self.error(span),
        }
    }

    /// One step further into a place: `.name`
    pub(super) fn field_step(&mut self, base: &Type, name: &Name) -> Option<(StepKind, Type)> {
        let (index, ty) = self.find_field(base, name)?;
        Some((StepKind::Field(index), ty))
    }

    /// The number and the type of a field, or an error if there is none.
    fn find_field(&mut self, base: &Type, name: &Name) -> Option<(usize, Type)> {
        let base = self.look(base);
        if base.is_settled() || name.is_missing() {
            return None;
        }
        if matches!(base, Type::Unknown(_)) {
            self.need_type(&base);
            return None;
        }
        let globals = self.globals;
        let mut names = Vec::new();
        if let Type::Struct(id) = base {
            let fields = &globals.structs[id.0].fields;
            if let Some(index) = fields.iter().position(|field| field.name == name.text) {
                self.note(name.span, What::Field(id, index));
                return Some((index, fields[index].ty.clone()));
            }
            names.extend(fields.iter().map(|field| field.name.as_str()));
        }
        if let Type::MapEntry(key, value) = &base {
            let index = match name.text.as_str() {
                "key" => Some(0),
                "value" => Some(1),
                _ => None,
            };
            if let Some(index) = index {
                self.note(name.span, What::EntryPart(base.clone(), index));
                let part = [key, value][index];
                return Some((index, (**part).clone()));
            }
            names.extend(["key", "value"]);
        }
        self.report_unknown_field(name, base, names);
        None
    }

    /// `names` are the fields that could have been meant.
    pub(super) fn report_unknown_field(&mut self, name: &Name, of: Type, names: Vec<&str>) {
        let of = self.unknowns.fill(&of);
        let mut error = errors::unknown_field(&self.globals.show(&of), &name.text, name.span);
        let is_function = matches!(of, Type::Struct(_) | Type::Enum(_))
            && self.globals.function_called(&name.text).is_some();
        if methods_of(&of).any(|info| info.name == name.text) || is_function {
            let end = Span::at(name.span.end);
            error = error.with_fix("to call a function, add `( )`", vec![Edit::new(end, "()")]);
        } else if let Some(better) = similar(&name.text, names.iter().copied()) {
            error = errors::did_you_mean(error, name.span, better);
        } else if !names.is_empty() {
            let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
            error = error.with_help(format!("it has {}", errors::listed(&names)));
        } else if let Type::Option(_) | Type::Result(..) = of {
            error = error.with_help("get the value out of it first, with `match` or `?`");
        }
        let mistake = format!("{}.{}", self.globals.show(&of), name.text);
        self.reports.join(mistake, error);
    }

    /// `base[index]` on an array or a map.
    pub(super) fn index(&mut self, base: &ast::Expr, index: &ast::Expr, span: Span) -> Expr {
        let base = self.expr(base, None);
        let Some((index, ty)) = self.item(&base.ty, base.span, index) else {
            return self.error(span);
        };
        Expr {
            kind: ExprKind::Index {
                base: Box::new(base),
                index: Box::new(index),
            },
            ty,
            span,
        }
    }

    /// Checks an index, and gives back the type of the item.
    pub(super) fn item(
        &mut self,
        base: &Type,
        base_span: Span,
        index: &ast::Expr,
    ) -> Option<(Expr, Type)> {
        let ty = self.look(base);
        if let Type::Array(item) = ty {
            let want = Want {
                ty: Type::Int,
                why: Why::general("An index is an Int. The first item has the index 0."),
            };
            return Some((self.expr(index, Some(&want)), *item));
        }
        if let Type::Map(key, value) = ty {
            let want = Want {
                ty: *key,
                why: Why::general("What stands in the `[ ]` of a map is one of its keys."),
            };
            return Some((self.expr(index, Some(&want)), *value));
        }
        self.expr(index, None);
        if matches!(ty, Type::Unknown(_)) {
            self.need_type(&ty);
        } else if !ty.is_settled() {
            let one = self.globals.one(&self.unknowns.fill(&ty));
            let mut error = errors::no_index(base_span, &one);
            if ty == Type::String {
                let whole = Span::new(base_span.end, index.span.end + 1);
                let code = self.code(index.span);
                error = error
                    .with_explanation(
                        "A character can take several bytes, so finding one by its number \
                         means walking through the text.",
                    )
                    .with_fix(
                        "`chars` gives an array with all the characters",
                        vec![Edit::new(whole, format!(".chars()[{code}]"))],
                    );
            }
            self.reports.add(error);
        }
        None
    }
}
