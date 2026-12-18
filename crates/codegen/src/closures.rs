//! Functions as values.
//!
//! A function value is an object. Its first field is a reference to code, and
//! that code gets the object itself as its first parameter. A closure is such
//! an object with more fields: the variables that it took along. So whoever
//! calls a function value doesn't have to know which kind it is.
//!
//! A captured `let` is copied into the object, because it never changes. A
//! captured `var` lives in a box, a small object with one field, and the
//! closure and the code around it both hold that box. This is how they see
//! each other's changes.

use nawia_diagnostics::Span;
use nawia_interp::panics;
use nawia_types::tree::{Closure, Expr};
use nawia_types::{BuiltIn, FunctionId, LocalId, Type};
use wasm_encoder::{HeapType, Instruction as I, ValType};

use crate::function::{Builder, Flow, Use, Variable, field_get};
use crate::helpers::{Helper, Shape};
use crate::layout::{CODE, reference};
use crate::strings::program_text;

/// Something with a name that can be used as a value. It needs a function in
/// between, which takes the object and passes the rest on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Callee {
    Function(FunctionId),
    /// The variant with this number, of the enum that the function gives back.
    Variant(usize),
    BuiltIn(BuiltIn),
}

/// Whether `panic` can be behind a function value of this type. Then the code
/// that calls it has to say where it is, because the message of the panic
/// shows the call.
fn can_be_panic(ty: &Type) -> bool {
    matches!(ty, Type::Function(params, _) if **params == [Type::String])
}

impl Builder<'_, '_> {
    /// Puts a function with a name on the stack, as a value of the type `ty`.
    pub fn function_value(&mut self, callee: Callee, ty: &Type) {
        let info = self.context.layout.function(ty);
        let wrapper = self.context.helper(Helper::Wrapper(callee, ty.clone()));
        self.context.module.use_as_value(wrapper);
        self.add_all([I::RefFunc(wrapper), I::StructNew(info.ty)]);
    }

    /// `fn(x) { x + n }`: makes the code of the closure, and puts an object
    /// with that code and the captured variables on the stack. `span` is the
    /// whole closure.
    pub fn closure(&mut self, closure: &Closure, ty: &Type, span: Span) {
        let info = self.context.layout.function(ty);
        let captured: Vec<(LocalId, Variable)> = (closure.captures.iter())
            .map(|&local| (local, self.variable(local)))
            .collect();
        let fields: Vec<ValType> = (captured.iter())
            .filter_map(|(_, variable)| match *variable {
                Variable::Nothing => None,
                Variable::Plain(_, value) => Some(value),
                Variable::Boxed { ty, .. } => Some(reference(ty)),
            })
            .collect();
        let object = self.context.layout.closure(&info, &fields);
        let around = self.function.expect("closures are inside of functions");
        let name = format!("a closure in {}", around.name);
        let index = self.context.module.declare(&name, info.code);
        self.context.module.use_as_value(index);
        // A closure has no name that a message could point at, so its `fn`
        // stands for it.
        let keyword = Span::new(span.start, span.start + 2);
        self.context.places.push((index, keyword));

        let mut code = Builder::empty(&mut *self.context, 1);
        code.function = Some(around);
        code.result = info.result.clone();
        code.take_params(&closure.params);
        code.captures = closure.captures.clone();
        // The object arrives as any function of this type. This one knows
        // that it is its own closure, and takes the variables out.
        let this = code.local(reference(object));
        code.add(I::LocalGet(0));
        code.add(I::RefCastNonNull(HeapType::Concrete(object)));
        code.add(I::LocalSet(this));
        let mut field = CODE + 1;
        for &(local, variable) in &captured {
            let mut take = |code: &mut Builder, ty: ValType| {
                let place = code.local(ty);
                code.add_all([I::LocalGet(this), field_get(object, field)]);
                code.add(I::LocalSet(place));
                field += 1;
                place
            };
            let inside = match variable {
                Variable::Nothing => Variable::Nothing,
                Variable::Plain(_, value) => Variable::Plain(take(&mut code, value), value),
                Variable::Boxed { ty, value, .. } => Variable::Boxed {
                    local: take(&mut code, reference(ty)),
                    ty,
                    value,
                },
            };
            code.variables.insert(local, inside);
        }
        let _ = code.block(&closure.body, Use::Move);
        let code = code.finish();
        self.context.module.define(index, code);

        self.add(I::RefFunc(index));
        for (local, variable) in captured {
            match variable {
                Variable::Nothing => {}
                Variable::Plain(..) => {
                    // The variable and the closure hold the value now.
                    self.read(local);
                    let ty = self.local_type(local);
                    self.mark(&ty);
                }
                Variable::Boxed { local: place, .. } => self.add(I::LocalGet(place)),
            }
        }
        self.add(I::StructNew(object));
    }

    /// `callee(args)`, where the callee is a value. `span` is the whole call.
    pub fn call_value(&mut self, callee: &Expr, args: &[Expr], span: Span) -> Flow {
        let info = self.context.layout.function(&callee.ty);
        // A function never changes, so nothing has to be kept safe from the
        // arguments.
        self.eval(callee, Use::Peek)?;
        let object = reference(info.ty);
        let held = self.temp(object);
        self.add(I::LocalTee(held));
        for arg in args {
            self.expr(arg)?;
        }
        self.set_site(&callee.ty, span);
        self.call_held(held, &callee.ty);
        self.free(object, held);
        Flow::Continue(())
    }

    /// Calls the function value in the variable `held`. The object itself and
    /// the arguments are on the stack. If the value can be `panic`,
    /// [`set_site`](Self::set_site) has to come first.
    pub fn call_held(&mut self, held: u32, ty: &Type) {
        let info = self.context.layout.function(ty);
        self.add_all([I::LocalGet(held), field_get(info.ty, CODE)]);
        self.add(I::CallRef(info.code));
    }

    /// Says where the next call of a function value of the type `ty` is, if
    /// that value can be `panic`. `span` is the code that the message of the
    /// panic points at.
    pub fn set_site(&mut self, ty: &Type, span: Span) {
        if !can_be_panic(ty) {
            return;
        }
        let marks = self.context.messages.marks;
        let table = self.text_table(|title, rest| {
            panics::by_program(&program_text(title, rest, marks.title, marks.rest), span)
        });
        let site = self.context.site();
        self.add_all([I::I32Const(table), I::GlobalSet(site)]);
    }

    // The functions in between.

    pub fn wrapper_shape(&mut self, callee: Callee, ty: &Type) -> Shape {
        let info = self.context.layout.function(ty);
        let name = match callee {
            Callee::Function(id) => self.context.program.functions[id.0].name.clone(),
            Callee::Variant(index) => self.context.variant_name(&info.result, index),
            Callee::BuiltIn(function) => function.name().to_string(),
        };
        let mut params = vec![reference(info.ty)];
        params.extend(info.params.iter().filter_map(|ty| self.value_type(ty)));
        Shape {
            name: format!("{name} as a value"),
            params,
            result: self.value_type(&info.result),
            ty: Some(info.code),
        }
    }

    /// The first parameter is the object, which a function with a name has no
    /// use for. The others are passed on.
    pub fn wrapper_body(&mut self, callee: Callee, ty: &Type) {
        let info = self.context.layout.function(ty);
        let count = (info.params.iter())
            .filter(|ty| self.value_type(ty).is_some())
            .count() as u32;
        let pass_on = |code: &mut Self| {
            for param in 1..=count {
                code.add(I::LocalGet(param));
            }
        };
        match callee {
            Callee::Function(id) => {
                pass_on(self);
                self.call(id);
            }
            Callee::Variant(index) => {
                self.add(I::I32Const(index as i32));
                pass_on(self);
                self.new_variant(index, &info.result);
            }
            Callee::BuiltIn(BuiltIn::Panic) => {
                // Whoever called this has said where the call is.
                pass_on(self);
                let site = self.context.site();
                self.stop_with_text(None, I::GlobalGet(site));
            }
            Callee::BuiltIn(function) => {
                pass_on(self);
                self.built_in_call(function, &info.params[0]);
            }
        }
    }
}
