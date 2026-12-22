//! Operators.

use nawia_diagnostics::Span;
use nawia_syntax::ast::{self, BinaryOp, UnaryOp};

use super::{Body, Later, Want, Why};
use crate::tree::{Expr, ExprKind};
use crate::{Type, errors};

/// One side of an operator.
#[derive(Debug, Clone, Copy)]
pub(super) struct Side<'e> {
    pub ty: &'e Type,
    pub span: Span,
    /// The value, if it is one that a fix can change.
    pub value: Option<&'e Expr>,
}

impl<'e> Side<'e> {
    pub fn of(value: &'e Expr) -> Self {
        Side {
            ty: &value.ty,
            span: value.span,
            value: Some(value),
        }
    }
}

/// Whether an operator has an answer for two values of this type.
pub(super) fn works_on(op: BinaryOp, ty: &Type) -> bool {
    match op {
        BinaryOp::Add
        | BinaryOp::Less
        | BinaryOp::LessEqual
        | BinaryOp::Greater
        | BinaryOp::GreaterEqual => matches!(ty, Type::Int | Type::Float | Type::String),
        BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Remainder => {
            matches!(ty, Type::Int | Type::Float)
        }
        BinaryOp::Equal | BinaryOp::NotEqual => true,
        BinaryOp::And | BinaryOp::Or => *ty == Type::Bool,
    }
}

impl Body<'_> {
    pub(super) fn unary(&mut self, op: UnaryOp, operand: &ast::Expr, span: Span) -> Expr {
        match op {
            UnaryOp::Not => {
                let want = Want {
                    ty: Type::Bool,
                    why: Why::general("`!` turns `true` into `false` and back. It needs a Bool."),
                };
                let operand = self.expr(operand, Some(&want));
                Expr {
                    kind: ExprKind::Not(Box::new(operand)),
                    ty: Type::Bool,
                    span,
                }
            }
            UnaryOp::Negate => {
                let operand = self.expr(operand, None);
                let ty = match self.look(&operand.ty) {
                    ty @ (Type::Int | Type::Float | Type::Never | Type::Error) => ty,
                    ty @ Type::Unknown(_) => {
                        // `-x` is `0 - x` as far as types are concerned.
                        self.later.push(Later::Operator {
                            op: BinaryOp::Subtract,
                            span,
                            ty: ty.clone(),
                        });
                        ty
                    }
                    ty => {
                        let one = self.globals.one(&self.unknowns.fill(&ty));
                        let error =
                            errors::operator("-", Span::new(span.start, span.start + 1), &one);
                        let error = error.with_label(operand.span, format!("this is {one}"));
                        self.reports.add(error.with_explanation(
                            "A `-` in front of a value works only on an Int or a Float.",
                        ));
                        Type::Error
                    }
                };
                Expr {
                    kind: ExprKind::Negate(Box::new(operand)),
                    ty,
                    span,
                }
            }
        }
    }

    pub(super) fn binary(
        &mut self,
        op: BinaryOp,
        op_span: Span,
        operands: (&ast::Expr, &ast::Expr),
        span: Span,
    ) -> Expr {
        let (left, right, ty);
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            let want = Want {
                ty: Type::Bool,
                why: Why::new(
                    op_span,
                    format!("`{}` needs a Bool on both sides", op.symbol()),
                ),
            };
            left = self.expr(operands.0, Some(&want));
            right = self.expr(operands.1, Some(&want));
            ty = Type::Bool;
        } else {
            left = self.expr(operands.0, None);
            right = self.expr(operands.1, None);
            let operand = self.operator(op, op_span, Side::of(&left), Side::of(&right));
            ty = match op {
                BinaryOp::Add
                | BinaryOp::Subtract
                | BinaryOp::Multiply
                | BinaryOp::Divide
                | BinaryOp::Remainder => operand,
                _ => Type::Bool,
            };
        }
        Expr {
            kind: ExprKind::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
            ty,
            span,
        }
    }

    /// Checks that an operator works on its two sides, and gives back the type
    /// that both have.
    pub(super) fn operator(
        &mut self,
        op: BinaryOp,
        op_span: Span,
        left: Side,
        right: Side,
    ) -> Type {
        let both = left.span.to(right.span);
        let left_type = self.look(left.ty);
        let right_type = self.look(right.ty);
        if left_type.is_settled() {
            return match left_type {
                Type::Never => right_type,
                _ => Type::Error,
            };
        }
        if right_type == Type::Error {
            return Type::Error;
        }
        let fits = self.unknowns.unify(&right_type, &left_type, right.span);
        let ty = self.look(&left_type);
        if fits.is_ok() && matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
            self.later.push(Later::Compare {
                span: both,
                ty: ty.clone(),
            });
            return ty;
        }
        if fits.is_ok() && matches!(ty, Type::Unknown(_)) {
            self.later.push(Later::Operator {
                op,
                span: op_span,
                ty: ty.clone(),
            });
            return ty;
        }
        if fits.is_ok() && works_on(op, &ty) {
            return ty;
        }
        self.report_operator(op, op_span, left, right);
        Type::Error
    }

    fn report_operator(&mut self, op: BinaryOp, op_span: Span, left: Side, right: Side) {
        let symbol = self.code(op_span);
        let globals = self.globals;
        let left_type = self.unknowns.fill(left.ty);
        let right_type = self.unknowns.fill(right.ty);
        let types = match left_type == right_type {
            true => globals.show(&left_type),
            false => format!(
                "{} and {}",
                globals.one(&left_type),
                globals.one(&right_type)
            ),
        };
        let mut error = errors::operator(symbol, op_span, &types)
            .with_label(left.span, format!("this is {}", globals.one(&left_type)))
            .with_label(right.span, format!("this is {}", globals.one(&right_type)));

        let is_text = |ty: &Type| *ty == Type::String;
        let is_number = |ty: &Type| matches!(ty, Type::Int | Type::Float);
        // The side that a method could turn into the type of the other one.
        let fix = match (&left_type, &right_type) {
            (Type::Int, Type::Float) => Some((left, "to_float", "turn the Int into a Float")),
            (Type::Float, Type::Int) => Some((right, "to_float", "turn the Int into a Float")),
            (a, Type::Int | Type::Float | Type::Bool) if is_text(a) && op == BinaryOp::Add => {
                Some((right, "to_string", "turn the other side into text"))
            }
            (Type::Int | Type::Float | Type::Bool, b) if is_text(b) && op == BinaryOp::Add => {
                Some((left, "to_string", "turn the other side into text"))
            }
            _ => None,
        };
        if let Some((side, method, message)) = fix
            && let Some(value) = side.value
            && !self.is_in_constant()
        {
            error = error.with_fix(message, self.call_after(value, method));
        }
        let has_fix = !error.help.is_empty();
        let is_comparison = matches!(op, BinaryOp::Equal | BinaryOp::NotEqual);
        let is_ordering = matches!(
            op,
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual
        );
        if has_fix {
            // The fix says it all.
        } else if is_number(&left_type) && is_number(&right_type) && left.value.is_none() {
            // `count += 1.5`
            error = error.with_help(format!(
                "`{}` is {} and stays one. Make it {} from the start, or use {} on the right",
                self.code(left.span),
                globals.one(&left_type),
                globals.one(&right_type),
                globals.one(&left_type),
            ));
        } else if is_number(&left_type) && is_number(&right_type) {
            error = error.with_help(
                "write both sides with the same type. A whole number becomes a Float with \
                 `.0`, as in `2.0`",
            );
        } else if is_ordering && left_type == right_type {
            match &left_type {
                Type::Array(_) | Type::Map(..) => {
                    error = error.with_help(
                        "to compare how many items they have, write `.length()` behind both \
                         sides",
                    );
                }
                Type::Struct(id) => {
                    let fields = &globals.structs[id.0].fields;
                    let has_order =
                        |ty: &Type| matches!(ty, Type::Int | Type::Float | Type::String);
                    if let Some(field) = fields.iter().find(|field| has_order(&field.ty)) {
                        error = error.with_help(format!(
                            "to compare a field of the two, write it behind both sides, as \
                             in `.{}`",
                            field.name
                        ));
                    }
                }
                _ => {}
            }
        } else if left_type == Type::Bool && right_type == Type::Bool && !is_comparison {
            error = error.with_help(
                "to ask whether both are true, write `&&`. To ask whether one of them is, \
                 write `||`",
            );
        } else if is_comparison
            && (is_number(&left_type) && is_text(&right_type)
                || is_text(&left_type) && is_number(&right_type))
        {
            error = error.with_help(
                "`to_string()` turns a number into text, and `parse_int()` reads a number \
                 from text",
            );
        }
        if left_type != right_type {
            let explanation = match is_number(&left_type) && is_number(&right_type) {
                true => "Types never convert by themselves, not even numbers.",
                false => "Both sides need to have the same type.",
            };
            error = error.with_explanation(explanation);
        } else {
            error = error.with_explanation(match op {
                BinaryOp::Add => "`+` adds two numbers, or joins two Strings.",
                BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual => {
                    "Only numbers and Strings have an order, so only they can be smaller or \
                     bigger than others."
                }
                _ => "This works only on two Ints or two Floats.",
            });
            if op == BinaryOp::Add && matches!(left_type, Type::Array(_)) {
                error = error.with_help("to join two arrays, use `concat`: `a.concat(b)`");
            }
        }
        let inside = |ty: &Type| match ty {
            Type::Option(_) => Some("the Option"),
            Type::Result(..) => Some("the Result"),
            _ => None,
        };
        if let Some(what) = inside(&left_type).or_else(|| inside(&right_type)) {
            error = error.with_help(format!(
                "get the value out of {what} first, with `match`, `?` or `unwrap_or`"
            ));
        }
        self.reports.add(error);
    }

    /// Looks at the operators whose types were not known before.
    pub(super) fn check_later(&mut self) {
        for check in std::mem::take(&mut self.later) {
            match check {
                Later::Operator { op, span, ty } => {
                    let ty = self.unknowns.fill(&ty);
                    if ty.is_settled() || matches!(ty, Type::Unknown(_)) || works_on(op, &ty) {
                        continue;
                    }
                    let one = self.globals.one(&ty);
                    let error = errors::operator(self.code(span), span, &one);
                    self.reports.add(error.with_explanation(format!(
                        "It is used on {one} here. The type was decided further down."
                    )));
                }
                Later::Needs { needs, span, ty } => self.check_needs(needs, span, &ty),
                Later::Unused(unused) => self.check_unused(&unused),
                Later::Match(cases) => self.check_cases(&cases),
                Later::Compare { span, ty } => {
                    let ty = self.unknowns.fill(&ty);
                    if self.globals.has_function(&ty) {
                        let error = errors::compare_functions(span, &self.globals.one(&ty));
                        self.reports.add(error);
                    }
                }
            }
        }
    }
}
