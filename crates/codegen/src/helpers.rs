//! Functions that the compiler writes itself and adds to a program, such as
//! the one that joins two Strings. Only those that a program needs are made.

use wasm_encoder::ValType;

use crate::Context;
use crate::function::Builder;

/// A function that the compiler writes itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Helper {}

/// What is known of a helper before its code is there.
pub(crate) struct Shape {
    /// For the messages of engines.
    pub name: String,
    pub params: Vec<ValType>,
    pub result: Option<ValType>,
}

impl Context<'_> {
    /// The number of a helper. The first time that one is asked for, it is
    /// made. It gets its number before its code, because a helper for a type
    /// that contains itself calls itself.
    pub fn helper(&mut self, helper: Helper) -> u32 {
        if let Some(&function) = self.helpers.get(&helper) {
            return function;
        }
        let shape = self.shape(&helper);
        let params = shape.params.len() as u32;
        let ty = self.layout.signature((shape.params, shape.result));
        let function = self.module.declare(&shape.name, ty);
        self.helpers.insert(helper.clone(), function);
        let mut builder = Builder::empty(self, params);
        builder.body(&helper);
        let code = builder.finish();
        self.module.define(function, code);
        function
    }

    fn shape(&mut self, helper: &Helper) -> Shape {
        match *helper {}
    }
}

impl Builder<'_, '_> {
    /// The code of a helper. Its parameters are the first variables.
    fn body(&mut self, helper: &Helper) {
        match *helper {}
    }
}
