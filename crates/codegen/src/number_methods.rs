//! The methods of Int and Float.
//!
//! Many of them are one instruction of WebAssembly. The ones that can stop
//! the program, or that take many steps, are functions of the runtime.

use nawia_diagnostics::Span;
use nawia_interp::panics::{self, NotAnInt, Size};
use nawia_types::Method;
use nawia_types::tree::Expr;
use wasm_encoder::{BlockType, Instruction as I, ValType};

use crate::function::{Builder, Flow, Use};
use crate::helpers::{Helper, Shape};
use crate::layout::reference;
use crate::runtime::Full;

/// The longest text that `to_fixed` can give: the biggest Float has 309
/// digits before the point, and up to 100 follow. This is more than enough.
const FIXED_ROOM: i64 = 512;

/// The first Float that is too big for an Int. It is a power of two, so it
/// is exact, and so is the same number below zero, which still fits.
const INT_LIMIT: f64 = 9_223_372_036_854_775_808.0;

impl Builder<'_, '_> {
    /// Calls a method of a number. `span` is the whole call.
    pub fn number_method(
        &mut self,
        method: Method,
        receiver: &Expr,
        args: &[Expr],
        span: Span,
    ) -> Flow {
        self.eval(receiver, Use::Peek)?;
        for arg in args {
            self.eval(arg, Use::Peek)?;
        }
        let marks = self.context.messages.marks;
        let runtime = &self.context.runtime;
        let (int_abs, int_pow) = (runtime.int_abs, runtime.int_pow);
        // `support.rs` asks for the big runtime if the program needs it.
        let full = |pick: fn(Full) -> u32| I::Call(pick(runtime.full.expect("the big runtime")));
        match method {
            Method::IntToFloat => self.add(I::F64ConvertI64S),
            Method::IntAbs => {
                self.message(&panics::abs(marks.first, span));
                self.add(I::Call(int_abs));
            }
            Method::IntPow => {
                self.message(&panics::negative_power(marks.first, marks.second, span));
                for size in [Size::TooBig, Size::TooSmall] {
                    self.message(&panics::power(size, marks.first, marks.second, span));
                }
                self.add(I::Call(int_pow));
            }
            Method::FloatSqrt => self.add(I::F64Sqrt),
            Method::FloatAbs => self.add(I::F64Abs),
            Method::FloatFloor => self.add(I::F64Floor),
            Method::FloatCeil => self.add(I::F64Ceil),
            Method::FloatTrunc => self.add(I::F64Trunc),
            Method::FloatRound => self.help(Helper::Round),
            Method::FloatPow => self.add(full(|full| full.float_pow)),
            Method::FloatExp => self.add(full(|full| full.float_exp)),
            Method::FloatLn => self.add(full(|full| full.float_ln)),
            Method::FloatSin => self.add(full(|full| full.float_sin)),
            Method::FloatCos => self.add(full(|full| full.float_cos)),
            Method::FloatTan => self.add(full(|full| full.float_tan)),
            Method::FloatAtan2 => self.add(full(|full| full.float_atan2)),
            Method::FloatIsNan => {
                // Only NaN is not equal to itself.
                let value = self.temp(ValType::F64);
                self.add_all([I::LocalTee(value), I::LocalGet(value), I::F64Ne]);
                self.free(ValType::F64, value);
            }
            Method::FloatToInt => {
                for problem in [NotAnInt::Nan, NotAnInt::TooBig, NotAnInt::TooSmall] {
                    self.message(&panics::not_an_int(problem, marks.float, span));
                }
                self.help(Helper::ToInt);
            }
            Method::FloatToFixed => {
                self.message(&panics::digits(marks.first, span));
                self.help(Helper::ToFixed);
            }
            _ => unreachable!("`{}` is no method of numbers", method.name()),
        }
        Flow::Continue(())
    }

    pub fn number_shape(&mut self, helper: &Helper) -> Shape {
        let (int, long, float) = (ValType::I32, ValType::I64, ValType::F64);
        let string = reference(self.context.layout.string);
        match helper {
            Helper::Round => Shape::new("Float.round", vec![float], Some(float)),
            Helper::ToInt => Shape::new("Float.to_int", vec![float, int, int, int], Some(long)),
            Helper::ToFixed => Shape::new("Float.to_fixed", vec![float, long, int], Some(string)),
            _ => unreachable!("{helper:?} has nothing to do with numbers"),
        }
    }

    pub fn number_body(&mut self, helper: &Helper) {
        match helper {
            // To the nearest whole number, and a half goes away from zero.
            // WebAssembly has an instruction that sends a half to the even
            // neighbour, which is not what Nawia promises.
            Helper::Round => {
                let whole = self.local(ValType::F64);
                self.add_all([I::LocalGet(0), I::F64Trunc, I::LocalSet(whole)]);
                // What was cut off. The subtraction is exact.
                self.add_all([I::LocalGet(0), I::LocalGet(whole), I::F64Sub, I::F64Abs]);
                self.add_all([I::F64Const(0.5.into()), I::F64Ge]);
                self.open(I::If(BlockType::Result(ValType::F64)));
                self.add_all([I::LocalGet(whole), I::F64Const(1.0.into()), I::LocalGet(0)]);
                self.add_all([I::F64Copysign, I::F64Add]);
                self.add_all([I::Else, I::LocalGet(whole)]);
                self.close();
            }
            // (value, message for NaN, for too big, for too small)
            Helper::ToInt => {
                let whole = self.local(ValType::F64);
                // The message shows the Float.
                let panic_float = self.context.runtime.floats().panic_float;
                let stop_if = |code: &mut Self, message: u32| {
                    code.open(I::If(BlockType::Empty));
                    code.add_all([I::LocalGet(message), I::LocalGet(0)]);
                    code.add_all([I::Call(panic_float), I::Unreachable]);
                    code.close();
                };
                self.add_all([I::LocalGet(0), I::LocalGet(0), I::F64Ne]);
                stop_if(self, 1);
                self.add_all([I::LocalGet(0), I::F64Trunc, I::LocalTee(whole)]);
                self.add_all([I::F64Const(INT_LIMIT.into()), I::F64Ge]);
                stop_if(self, 2);
                self.add_all([
                    I::LocalGet(whole),
                    I::F64Const((-INT_LIMIT).into()),
                    I::F64Lt,
                ]);
                stop_if(self, 3);
                self.add_all([I::LocalGet(whole), I::I64TruncF64S]);
            }
            // (value, digits, message): the runtime writes the text to the
            // free memory.
            Helper::ToFixed => {
                let full = self.context.runtime.full.expect("the big runtime");
                // Without a sign, a negative number is a huge one.
                self.add_all([I::LocalGet(1), I::I64Const(100), I::I64GtU]);
                self.open(I::If(BlockType::Empty));
                self.add_all([I::LocalGet(2), I::LocalGet(1), I::I64Const(0)]);
                self.panic();
                self.close();
                self.add(I::I64Const(FIXED_ROOM));
                self.help(Helper::Room);
                self.scratch_address();
                self.add_all([I::LocalGet(0), I::LocalGet(1), I::I32WrapI64]);
                self.scratch_address();
                self.add(I::Call(full.fixed_text));
                self.help(Helper::FromMemory);
            }
            _ => unreachable!("{helper:?} has nothing to do with numbers"),
        }
    }
}
