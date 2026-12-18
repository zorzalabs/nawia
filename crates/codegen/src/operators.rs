//! Operators. Maths with Ints has to notice when a result doesn't fit, while
//! the instructions of WebAssembly just wrap around.

use nawia_diagnostics::Span;
use nawia_interp::panics::{self, Size};
use nawia_types::Type;
use nawia_types::tree::{BinaryOp, Expr, ExprKind};
use wasm_encoder::{BlockType, Instruction as I};

use crate::function::{Builder, Flow, Scratch};

impl Builder<'_, '_> {
    /// Works on the two values of type `ty` on the stack. `right` is the code of
    /// the second one, and `span` is the whole expression. `&&` and `||` are not
    /// here, because they may skip their right side.
    pub fn operator(&mut self, op: BinaryOp, ty: &Type, right: &Expr, span: Span) {
        match ty {
            Type::Int => self.int_operator(op, right, span),
            Type::Float => match op {
                BinaryOp::Add => self.add(I::F64Add),
                BinaryOp::Subtract => self.add(I::F64Sub),
                BinaryOp::Multiply => self.add(I::F64Mul),
                BinaryOp::Divide => self.add(I::F64Div),
                BinaryOp::Equal => self.add(I::F64Eq),
                BinaryOp::NotEqual => self.add(I::F64Ne),
                BinaryOp::Less => self.add(I::F64Lt),
                BinaryOp::LessEqual => self.add(I::F64Le),
                BinaryOp::Greater => self.add(I::F64Gt),
                BinaryOp::GreaterEqual => self.add(I::F64Ge),
                _ => self.add(I::Call(self.context.runtime.float_remainder)),
            },
            Type::Bool => self.add(match op {
                BinaryOp::Equal => I::I32Eq,
                _ => I::I32Ne,
            }),
            Type::String => self.string_operator(op),
            // `() == ()`, with nothing on the stack.
            Type::Unit => self.add(I::I32Const((op == BinaryOp::Equal).into())),
            // Only `==` and `!=` work on values with parts.
            _ => self.equality(op, ty),
        }
    }

    fn int_operator(&mut self, op: BinaryOp, right: &Expr, span: Span) {
        // With most numbers, dividing can't go wrong.
        let is_safe = matches!(right.kind, ExprKind::Int(number) if number != 0 && number != -1);
        match op {
            BinaryOp::Add | BinaryOp::Subtract => self.sum(op, span),
            BinaryOp::Multiply => {
                self.overflow_message(op, Size::TooBig, span);
                self.overflow_message(op, Size::TooSmall, span);
                self.add(I::Call(self.context.runtime.multiply));
            }
            BinaryOp::Divide if is_safe => self.add(I::I64DivS),
            BinaryOp::Remainder if is_safe => self.add(I::I64RemS),
            BinaryOp::Divide => {
                self.zero_message(op, span);
                self.overflow_message(op, Size::TooBig, span);
                self.add(I::Call(self.context.runtime.divide));
            }
            BinaryOp::Remainder => {
                self.zero_message(op, span);
                self.add(I::Call(self.context.runtime.remainder));
            }
            BinaryOp::Equal => self.add(I::I64Eq),
            BinaryOp::NotEqual => self.add(I::I64Ne),
            BinaryOp::Less => self.add(I::I64LtS),
            BinaryOp::LessEqual => self.add(I::I64LeS),
            BinaryOp::Greater => self.add(I::I64GtS),
            BinaryOp::GreaterEqual => self.add(I::I64GeS),
            BinaryOp::And | BinaryOp::Or => unreachable!("the checker allows only Bools here"),
        }
    }

    /// `a + b` and `a - b`. The check is here and not in the runtime, because
    /// these are in every loop, and calls cost time.
    fn sum(&mut self, op: BinaryOp, span: Span) {
        let Scratch { a, b, result } = self.scratch();
        let is_sum = op == BinaryOp::Add;
        self.add_all([I::LocalSet(b), I::LocalTee(a), I::LocalGet(b)]);
        self.add(if is_sum { I::I64Add } else { I::I64Sub });
        self.add(I::LocalSet(result));
        // The highest bit is the sign. A sum is wrong if both numbers have the
        // same sign and the result has another one. A difference is wrong if
        // the numbers have different signs, and the result has another one than
        // the first number. So in both cases, two pairs of signs are different.
        self.add_all([I::LocalGet(a), I::LocalGet(result), I::I64Xor]);
        self.add(I::LocalGet(b));
        self.add(I::LocalGet(if is_sum { result } else { a }));
        self.add_all([I::I64Xor, I::I64And, I::I64Const(0), I::I64LtS]);
        self.open(I::If(BlockType::Empty));
        self.overflow_message(op, Size::TooBig, span);
        self.overflow_message(op, Size::TooSmall, span);
        self.add_all([I::LocalGet(a), I::I64Const(0)]);
        self.add(if is_sum { I::I64GtS } else { I::I64GeS });
        self.add(I::Select);
        self.add_all([I::LocalGet(a), I::LocalGet(b)]);
        self.panic();
        self.close();
        self.add(I::LocalGet(result));
    }

    /// `-value`
    pub fn negate(&mut self, value: &Expr, span: Span) -> Flow {
        if let ExprKind::Int(number) = value.kind
            && let Some(number) = number.checked_neg()
        {
            self.add(I::I64Const(number));
            return Flow::Continue(());
        }
        self.expr(value)?;
        if value.ty == Type::Float {
            self.add(I::F64Neg);
            return Flow::Continue(());
        }
        let Scratch { a, .. } = self.scratch();
        self.add_all([I::LocalTee(a), I::I64Const(i64::MIN), I::I64Eq]);
        self.open(I::If(BlockType::Empty));
        let message = panics::negation(self.context.messages.marks.first, span);
        self.message(&message);
        self.add_all([I::LocalGet(a), I::I64Const(0)]);
        self.panic();
        self.close();
        self.add_all([I::I64Const(0), I::LocalGet(a), I::I64Sub]);
        Flow::Continue(())
    }

    /// Stops the program. The message and its two numbers are on the stack.
    pub fn panic(&mut self) {
        self.add(I::Call(self.context.runtime.panic));
        self.add(I::Unreachable);
    }

    fn overflow_message(&mut self, op: BinaryOp, size: Size, span: Span) {
        let marks = self.context.messages.marks;
        let message = panics::overflow(op, size, marks.first, marks.second, span);
        self.message(&message);
    }

    fn zero_message(&mut self, op: BinaryOp, span: Span) {
        let message = panics::by_zero(op, self.context.messages.marks.first, span);
        self.message(&message);
    }
}
