//! Expressions.

use nawia_diagnostics::Span;
use nawia_syntax::ast::{self, StringPart};

use super::{Body, Decider, Later, Want, Why};
use crate::built_in::Needs;
use crate::declarations::TO_STRING;
use crate::infer::Origin;
use crate::tree::{Expr, ExprKind};
use crate::{Type, errors};

impl Body<'_> {
    /// Checks an expression. With a `want`, the value is compared with it, and
    /// a difference is reported.
    pub(super) fn expr(&mut self, expr: &ast::Expr, want: Option<&Want>) -> Expr {
        let span = expr.span;
        let value = match &expr.kind {
            // These hand the `want` on to the parts that give their value. So
            // a mistake is reported there, and not for the whole expression.
            ast::ExprKind::Paren(inner) => {
                return Expr {
                    span,
                    ..self.expr(inner, want)
                };
            }
            ast::ExprKind::Block(block) => {
                let block = self.block(block, want);
                return Expr {
                    ty: block.ty.clone(),
                    kind: ExprKind::Block(block),
                    span,
                };
            }
            ast::ExprKind::If {
                condition,
                then,
                otherwise,
            } => return self.if_expr(condition, then, otherwise.as_deref(), want, span),
            ast::ExprKind::Match { subject, arms } => {
                return self.match_expr(subject, arms, want, span);
            }
            ast::ExprKind::Try(value) => self.question(value, span),
            ast::ExprKind::Map(entries) => return self.map(entries, want, span),
            ast::ExprKind::Return(value) => self.return_expr(value.as_deref(), span),
            ast::ExprKind::Break => self.jump(ExprKind::Break, span),
            ast::ExprKind::Continue => self.jump(ExprKind::Continue, span),
            ast::ExprKind::Call { callee, args } => self.call(callee, args, want, span),
            ast::ExprKind::Struct { name, fields } => self.struct_literal(name, fields, span),
            ast::ExprKind::Field { base, name } => self.field(base, name, span),
            ast::ExprKind::Index { base, index } => self.index(base, index, span),
            ast::ExprKind::Variant { enum_name, name } => {
                self.variant(enum_name.as_ref(), name, want, span)
            }
            ast::ExprKind::Closure {
                params,
                result,
                body,
            } => self.closure(params, result.as_ref(), body, want, span),
            ast::ExprKind::Int(value) => Expr {
                kind: ExprKind::Int(*value),
                ty: Type::Int,
                span,
            },
            ast::ExprKind::Float(value) => Expr {
                kind: ExprKind::Float(*value),
                ty: Type::Float,
                span,
            },
            ast::ExprKind::Bool(value) => Expr {
                kind: ExprKind::Bool(*value),
                ty: Type::Bool,
                span,
            },
            ast::ExprKind::Unit => Expr {
                kind: ExprKind::Unit,
                ty: Type::Unit,
                span,
            },
            ast::ExprKind::String(parts) => self.string(parts, span),
            ast::ExprKind::Array(items) => self.array(items, want, span),
            ast::ExprKind::Name(name) => {
                let is_to_string = name == TO_STRING
                    && self.find_variable(name).is_none()
                    && !self.globals.is_constant(name);
                let value = match is_to_string {
                    true => self.name_to_string(want, span),
                    false => None,
                };
                value.unwrap_or_else(|| self.name(name, span))
            }
            ast::ExprKind::Unary { op, operand } => self.unary(*op, operand, span),
            ast::ExprKind::Binary {
                op,
                op_span,
                left,
                right,
            } => self.binary(*op, *op_span, (left, right), span),
            ast::ExprKind::Error(parts) => {
                for part in parts {
                    self.expr(part, None);
                }
                self.error(span)
            }
        };
        match want {
            Some(want) => self.fit(value, want),
            None => value,
        }
    }

    /// Stands for code with a mistake that is already reported.
    pub(super) fn error(&self, span: Span) -> Expr {
        Expr {
            kind: ExprKind::Unit,
            ty: Type::Error,
            span,
        }
    }

    fn string(&mut self, parts: &[StringPart], span: Span) -> Expr {
        let kind = match parts {
            [] => ExprKind::String(String::new()),
            [StringPart::Text(text)] => ExprKind::String(text.clone()),
            _ => ExprKind::Interpolation(
                (parts.iter())
                    .map(|part| match part {
                        StringPart::Text(text) => Expr {
                            kind: ExprKind::String(text.clone()),
                            ty: Type::String,
                            span,
                        },
                        StringPart::Code(code) => {
                            let value = self.expr(code, None);
                            self.needs(Needs::Printing, &value.ty, &value, value.span);
                            value
                        }
                    })
                    .collect(),
            ),
        };
        Expr {
            kind,
            ty: Type::String,
            span,
        }
    }

    fn array(&mut self, items: &[ast::Expr], want: Option<&Want>, span: Span) -> Expr {
        // Either the context says what the items are, or the first one does.
        let mut item_want = want.and_then(|want| match self.look(&want.ty) {
            Type::Array(item) => Some(Want {
                ty: *item,
                why: want.why.clone(),
            }),
            _ => None,
        });
        let item_type = match &item_want {
            Some(want) => want.ty.clone(),
            None => self.unknowns.fresh(Origin::Items, span),
        };
        let mut values = Vec::new();
        for item in items {
            let value = match &item_want {
                Some(want) => self.expr(item, Some(want)),
                None => {
                    let value = self.expr(item, None);
                    let ty = self.look(&value.ty);
                    if ty != Type::Never {
                        // The type is still unknown, so this always works.
                        let _ = self.unknowns.unify(&item_type, &ty, item.span);
                        let one = self.globals.one(&self.unknowns.fill(&ty));
                        item_want = Some(Want {
                            ty: item_type.clone(),
                            why: Why::new(item.span, format!("the first item is {one}"))
                                .decided_by(Decider::First {
                                    what: "items of an array",
                                }),
                        });
                    }
                    value
                }
            };
            values.push(value);
        }
        Expr {
            kind: ExprKind::Array(values),
            ty: Type::Array(Box::new(item_type)),
            span,
        }
    }
}

// Maps.
impl Body<'_> {
    /// `["a": 1, "b": 2]` and `[:]`
    fn map(&mut self, entries: &[(ast::Expr, ast::Expr)], want: Option<&Want>, span: Span) -> Expr {
        // Either the context says what the keys and the values are, or the
        // first entry does.
        let wanted = want.and_then(|want| match self.look(&want.ty) {
            Type::Map(key, value) => Some((*key, *value)),
            _ => None,
        });
        let (key_type, value_type) = wanted.clone().unwrap_or_else(|| {
            let key = self.unknowns.fresh(Origin::Entries, span);
            (key, self.unknowns.fresh(Origin::Entries, span))
        });
        let part_want = |ty: &Type| {
            (want.filter(|_| wanted.is_some())).map(|want| Want {
                ty: ty.clone(),
                why: want.why.clone(),
            })
        };
        let (mut key_want, mut value_want) = (part_want(&key_type), part_want(&value_type));
        let mut values = Vec::new();
        // The keys that are written out, as text, and where they are.
        let mut written: Vec<(String, Span)> = Vec::new();
        for (key, value) in entries {
            let key_value = self.map_part(key, &key_type, &mut key_want, "key");
            let value = self.map_part(value, &value_type, &mut value_want, "value");
            if let Some(text) = written_key(&key_value) {
                match written.iter().find(|(known, _)| *known == text) {
                    Some(&(_, first)) => {
                        let error = errors::key_twice(self.code(key.span), key.span, first);
                        self.reports.add(error);
                    }
                    None => written.push((text, key.span)),
                }
            }
            values.push((key_value, value));
        }
        self.later.push(Later::Needs {
            needs: Needs::Keys,
            span: entries.first().map_or(span, |(key, _)| key.span),
            ty: key_type.clone(),
        });
        Expr {
            kind: ExprKind::Map(values),
            ty: Type::Map(Box::new(key_type), Box::new(value_type)),
            span,
        }
    }

    /// A key or a value of a map literal. The first one decides the type of
    /// the others, if nothing else did.
    fn map_part(
        &mut self,
        part: &ast::Expr,
        ty: &Type,
        want: &mut Option<Want>,
        what: &str,
    ) -> Expr {
        if let Some(want) = want {
            return self.expr(part, Some(want));
        }
        let value = self.expr(part, None);
        let found = self.look(&value.ty);
        if found != Type::Never {
            // The type is still unknown, so this always works.
            let _ = self.unknowns.unify(ty, &found, part.span);
            let one = self.globals.one(&self.unknowns.fill(&found));
            *want = Some(Want {
                ty: ty.clone(),
                why: Why::new(part.span, format!("the first {what} is {one}")).decided_by(
                    Decider::First {
                        what: match what {
                            "key" => "keys of a map",
                            _ => "values of a map",
                        },
                    },
                ),
            });
        }
        value
    }
}

/// A key that is written out in a map literal, in a form that is the same
/// for two keys only if they are equal.
fn written_key(key: &Expr) -> Option<String> {
    match &key.kind {
        ExprKind::Int(number) => Some(number.to_string()),
        ExprKind::Bool(value) => Some(value.to_string()),
        ExprKind::String(text) => Some(format!("\"{text}\"")),
        ExprKind::Negate(inner) => Some(format!("-{}", written_key(inner)?)),
        _ => None,
    }
}
