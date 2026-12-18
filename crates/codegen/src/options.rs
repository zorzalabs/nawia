//! `Option` and `Result`: the `?` operator, their methods, and a `main` that
//! gives back an error.
//!
//! The code here is short enough to stand where it is used, so none of it is
//! a function of its own.

use nawia_diagnostics::Span;
use nawia_interp::panics;
use nawia_types::tree::Expr;
use nawia_types::{Method, Type};
use wasm_encoder::{Instruction as I, ValType};

use crate::function::{Builder, Flow, Use, field_get};
use crate::helpers::Helper;
use crate::layout::{TAG, reference};
use crate::strings::program_text;

/// The numbers of the variants. `Some` and `Ok` hold the value, `None` and
/// `Err` say that there is none.
const VALUE: usize = 0;
const NOTHING: usize = 1;

impl Builder<'_, '_> {
    /// Takes the `Option` or `Result` on the stack into a variable. Give it
    /// back with [`free`](Self::free).
    fn hold_variants(&mut self, ty: &Type) -> (ValType, u32) {
        let info = self.context.layout.variants(ty);
        let value = reference(info.base);
        let held = self.temp(value);
        self.add(I::LocalSet(held));
        (value, held)
    }

    /// Starts a frame with a result of the type `ty`. Its first half runs if
    /// the variable `held` has no value (`None` or `Err`), and the half behind
    /// an `else` runs if it has one.
    fn if_nothing(&mut self, held: u32, of: &Type, ty: &Type) {
        let info = self.context.layout.variants(of);
        // The tag is 1 for `None` and `Err`, which is also what "true" is.
        self.add_all([I::LocalGet(held), field_get(info.base, TAG)]);
        let ty = self.block_type(ty);
        self.open(I::If(ty));
    }

    /// Puts the value inside of a `Some` or an `Ok` on the stack.
    fn inside(&mut self, held: u32, of: &Type) {
        let info = self.context.layout.variants(of);
        self.add(I::LocalGet(held));
        self.payload(&info.variants[VALUE], 0);
    }

    /// Puts the `None` or `Err` in the variable `held` on the stack, as a
    /// value of the type `to`. Its type is `from`, and the two differ only in
    /// the type of the value that isn't there. For WebAssembly these are
    /// still two types, so it is made again.
    fn nothing_as(&mut self, held: u32, from: &Type, to: &Type) {
        if from == to {
            self.add(I::LocalGet(held));
            return;
        }
        self.add(I::I32Const(NOTHING as i32));
        if let Type::Result(..) = from {
            let info = self.context.layout.variants(from);
            self.add(I::LocalGet(held));
            self.payload(&info.variants[NOTHING], 0);
        }
        self.new_variant(NOTHING, to);
    }

    /// `value?`
    pub fn question(&mut self, value: &Expr) -> Flow {
        self.eval(value, Use::Peek)?;
        let (held_ty, held) = self.hold_variants(&value.ty);
        self.if_nothing(held, &value.ty, &Type::Unit);
        let result = self.result.clone();
        self.nothing_as(held, &value.ty, &result);
        self.add(I::Return);
        self.close();
        self.inside(held, &value.ty);
        self.free(held_ty, held);
        Flow::Continue(())
    }

    /// A method of an `Option` or a `Result`. `ty` is the type of its result,
    /// and `span` is the whole call.
    pub fn option_method(
        &mut self,
        method: Method,
        receiver: &Expr,
        args: &[Expr],
        ty: &Type,
        span: Span,
    ) -> Flow {
        let of = &receiver.ty;
        // Nothing can change the value while the arguments are worked out,
        // because an `Option` never changes in place.
        self.eval(receiver, Use::Peek)?;
        if let Method::OptionIsSome | Method::ResultIsOk = method {
            let info = self.context.layout.variants(of);
            self.add_all([field_get(info.base, TAG), I::I32Eqz]);
            return Flow::Continue(());
        }
        if let Method::OptionIsNone | Method::ResultIsErr = method {
            let info = self.context.layout.variants(of);
            self.add(field_get(info.base, TAG));
            return Flow::Continue(());
        }
        let (held_ty, held) = self.hold_variants(of);
        // The one argument, which is a function, another value or a message.
        let arg = match args.first() {
            Some(arg) => {
                self.expr(arg)?;
                self.value_type(&arg.ty).map(|ty| {
                    let temp = self.temp(ty);
                    self.add(I::LocalSet(temp));
                    (ty, temp, &arg.ty)
                })
            }
            None => None,
        };
        let get_arg = arg.map_or(I::Nop, |(_, temp, _)| I::LocalGet(temp));
        // Calls the function in the argument with what is inside of the
        // variant with this number.
        let call = |code: &mut Self, variant: usize| {
            let (_, function, function_ty) = arg.expect("a function is an object");
            let info = code.context.layout.variants(of);
            code.add_all([I::LocalGet(function), I::LocalGet(held)]);
            code.payload(&info.variants[variant], 0);
            code.set_site(function_ty, span);
            code.call_held(function, function_ty);
        };
        match method {
            Method::OptionUnwrapOr | Method::ResultUnwrapOr => {
                self.if_nothing(held, of, ty);
                self.add_all([get_arg, I::Else]);
                self.inside(held, of);
                self.close();
            }
            Method::OptionMap | Method::ResultMap => {
                self.if_nothing(held, of, ty);
                self.nothing_as(held, of, ty);
                self.add_all([I::Else, I::I32Const(VALUE as i32)]);
                call(self, VALUE);
                self.new_variant(VALUE, ty);
                self.close();
            }
            Method::OptionAndThen | Method::ResultAndThen => {
                self.if_nothing(held, of, ty);
                self.nothing_as(held, of, ty);
                self.add(I::Else);
                call(self, VALUE);
                self.close();
            }
            Method::ResultMapErr => {
                self.if_nothing(held, of, ty);
                self.add(I::I32Const(NOTHING as i32));
                call(self, NOTHING);
                self.new_variant(NOTHING, ty);
                self.add_all([I::Else, I::I32Const(VALUE as i32)]);
                self.inside(held, of);
                self.new_variant(VALUE, ty);
                self.close();
            }
            Method::OptionOkOr => {
                self.if_nothing(held, of, ty);
                self.add_all([I::I32Const(NOTHING as i32), get_arg]);
                self.new_variant(NOTHING, ty);
                self.add_all([I::Else, I::I32Const(VALUE as i32)]);
                self.inside(held, of);
                self.new_variant(VALUE, ty);
                self.close();
            }
            Method::ResultOk => {
                self.if_nothing(held, of, ty);
                self.add(I::I32Const(NOTHING as i32));
                self.new_variant(NOTHING, ty);
                self.add_all([I::Else, I::I32Const(VALUE as i32)]);
                self.inside(held, of);
                self.new_variant(VALUE, ty);
                self.close();
            }
            Method::OptionExpect | Method::ResultExpect => {
                self.if_nothing(held, of, &Type::Unit);
                self.add(get_arg);
                let marks = self.context.messages.marks;
                // For a `Result`, the message also shows the error. The
                // runtime cuts it if it is long.
                let (label, found) = match of {
                    Type::Result(..) => {
                        self.add(I::LocalGet(held));
                        (Some(of), marks.label.to_string())
                    }
                    _ => (None, "None".to_string()),
                };
                self.panic_with_text(label, |title, rest| {
                    let text = program_text(title, rest, marks.title, marks.rest);
                    panics::nothing_there(&text, &found, span)
                });
                self.close();
                self.inside(held, of);
            }
            _ => unreachable!("`{}` is no method of these types", method.name()),
        }
        self.free(held_ty, held);
        if let Some((ty, temp, _)) = arg {
            self.free(ty, temp);
        }
        Flow::Continue(())
    }

    /// What happens after `main`, if it gives back a `Result` of the type
    /// `ty`, which is on the stack: an error is shown, and the program ends
    /// with the exit code 1.
    pub fn end_of_main(&mut self, ty: &Type) {
        let Type::Result(_, error) = ty else {
            return;
        };
        let info = self.context.layout.variants(ty);
        let (held_ty, held) = self.hold_variants(ty);
        self.if_nothing(held, ty, &Type::Unit);
        self.add(I::LocalGet(held));
        self.payload(&info.variants[NOTHING], 0);
        self.as_text(error);
        self.add(I::I32Const(0));
        self.help(Helper::ToMemory);
        let length = self.temp(ValType::I32);
        self.add(I::LocalSet(length));
        self.scratch_address();
        self.add_all([I::LocalGet(length), I::Call(self.context.runtime.fail)]);
        self.add(I::Unreachable);
        self.close();
        self.free(ValType::I32, length);
        self.free(held_ty, held);
    }
}
