//! Calls with a dot, and the functions and methods that every program has.

use nawia_diagnostics::{Edit, Span};
use nawia_syntax::ast::{self, Name};

use super::calls::Callee;
use super::operators::works_on;
use super::{Body, Decider, Later, Want, Why};
use crate::built_in::{BuiltIn, MethodInfo, Needs, methods_of};
use crate::declarations::TO_STRING;
use crate::infer::Origin;
use crate::notes::What;
use crate::tree::{Expr, ExprKind, Place, Step, StepKind};
use crate::{FunctionId, Type, errors};
use nawia_diagnostics::similar;

/// What other languages call our methods, if the names are not similar.
fn foreign_method(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "len" | "size" | "count" => &["length"],
        "append" | "add" | "push_back" | "push_str" => &["push", "concat"],
        "reduce" | "foldl" => &["fold"],
        "for_each" | "forEach" => &["each"],
        "includes" | "has" => &["contains"],
        "substring" | "substr" => &["slice"],
        "sort" => &["sorted"],
        "reverse" => &["reversed"],
        "unwrap" | "get" => &["expect"],
        "some" => &["any"],
        "every" => &["all"],
        "upper" | "toUpperCase" | "to_uppercase" => &["to_upper"],
        "lower" | "toLowerCase" | "to_lowercase" => &["to_lower"],
        "strip" => &["trim"],
        "str" => &["to_string"],
        "flat_map" | "flatMap" => &["and_then"],
        "to_int" | "to_i" | "parseInt" | "atoi" | "int" => &["parse_int"],
        "to_float" | "to_f" | "parseFloat" | "atof" | "float" => &["parse_float"],
        _ => return None,
    })
}

impl Body<'_> {
    /// `base.name(args)`
    pub(super) fn dot_call(
        &mut self,
        base: &ast::Expr,
        name: &Name,
        args: &[ast::Expr],
        span: Span,
    ) -> Expr {
        let base = self.expr(base, None);
        let ty = self.look(&base.ty);
        if self.cursor_after_dot(&name.text, &ty, base.span) {
            return self.broken_call(args, span);
        }
        if matches!(ty, Type::Unknown(_)) {
            self.need_type(&ty);
        }
        if ty.is_settled() || matches!(ty, Type::Unknown(_)) || name.is_missing() {
            return self.broken_call(args, span);
        }

        // The order is in the specification, §6.
        if let Type::Struct(id) = ty {
            let fields = &self.globals.structs[id.0].fields;
            if let Some(index) = fields.iter().position(|field| field.name == name.text) {
                self.note(name.span, What::Field(id, index));
                return self.call_field(base, (index, name), args, span);
            }
        }
        if name.text == TO_STRING
            && let Some(id) = self.globals.own_to_string(&ty)
        {
            self.note(name.span, What::Function(id));
            return self.call_function_on(id, base, args, span);
        }
        if let Some(info) = methods_of(&ty).find(|info| info.name == name.text) {
            self.note(name.span, What::Method(info.method, ty.clone()));
            return self.call_method(info, base, args, name.span, span);
        }
        if let Some(id) = self.function_for(&name.text, &ty) {
            self.note(name.span, What::Function(id));
            return self.call_function_on(id, base, args, span);
        }
        let is_hidden = self.globals.function_called(&name.text).is_some();
        if let Some(function) = BuiltIn::called(&name.text).filter(|_| !is_hidden) {
            self.note(name.span, What::BuiltIn(function));
            return self.call_built_in(function, Some(base), args, name.span, span);
        }
        self.report_unknown_method(&base, &ty, name);
        self.broken_call(args, span)
    }

    /// The function of the program with this name, if its first parameter
    /// takes a value of this type.
    fn function_for(&self, name: &str, ty: &Type) -> Option<FunctionId> {
        if name == TO_STRING {
            return self.globals.own_to_string(ty);
        }
        let id = self.globals.function_called(name)?;
        let first = self.globals.functions[id.0].params.first()?;
        self.unknowns.could_be(ty, &first.ty).then_some(id)
    }

    /// `to_string(value)`, if the program has its own one for some types.
    pub(super) fn call_to_string(
        &mut self,
        name_span: Span,
        args: &[ast::Expr],
        span: Span,
    ) -> Option<Expr> {
        self.globals.own_to_strings().next()?;
        let (first, rest) = args.split_first()?;
        let value = self.expr(first, None);
        let ty = self.look(&value.ty);
        if matches!(ty, Type::Unknown(_)) {
            self.need_type(&ty);
        } else if let Some(id) = self.globals.own_to_string(&ty) {
            self.note(name_span, What::Function(id));
            return Some(self.call_function_on(id, value, rest, span));
        } else if !ty.is_settled() {
            // The others have only the method.
            self.method_as_function(TO_STRING, name_span, args, &[value], span);
        }
        Some(self.broken_call(rest, span))
    }

    /// `to_string` as a value, as in `shapes.map(to_string)`.
    pub(super) fn name_to_string(&mut self, want: Option<&Want>, span: Span) -> Option<Expr> {
        let globals = self.globals;
        let first = globals.own_to_strings().next()?;
        let wanted = match want.map(|want| self.unknowns.fill(&want.ty)) {
            Some(Type::Function(params, _)) => {
                params.first().and_then(|ty| globals.own_to_string(ty))
            }
            _ => None,
        };
        let Some(id) = wanted.or_else(|| (globals.own_to_strings().count() == 1).then_some(first))
        else {
            self.reports.add(errors::which_to_string(span));
            return Some(self.error(span));
        };
        let param = globals.functions[id.0].params[0].ty.clone();
        self.note(span, What::Function(id));
        Some(Expr {
            kind: ExprKind::Function(id),
            ty: Type::Function(vec![param], Box::new(Type::String)),
            span,
        })
    }

    fn call_function_on(
        &mut self,
        id: FunctionId,
        base: Expr,
        args: &[ast::Expr],
        span: Span,
    ) -> Expr {
        let signature = &self.globals.functions[id.0];
        let first = &signature.params[0];
        let want = Want {
            ty: first.ty.clone(),
            why: Why::new(first.ty_span, format!("`{}` takes this", signature.name)),
        };
        let base = self.fit(base, &want);
        let args = self.function_args(id, Some(base), args, span);
        Expr {
            kind: ExprKind::CallFunction { function: id, args },
            ty: signature.result.clone(),
            span,
        }
    }

    // Fields.

    /// Calls the function in a field. If that fails, and a function of the same
    /// name would have worked, the message explains which of them comes first.
    fn call_field(
        &mut self,
        base: Expr,
        field: (usize, &Name),
        args: &[ast::Expr],
        span: Span,
    ) -> Expr {
        let (index, name) = field;
        let Type::Struct(id) = self.look(&base.ty) else {
            unreachable!("only structs have fields");
        };
        let globals = self.globals;
        let of = &globals.structs[id.0];
        let ty = of.fields[index].ty.clone();
        let holds_function = matches!(ty, Type::Function(..));
        let callee = Expr {
            span: base.span.to(name.span),
            kind: ExprKind::Field {
                base: Box::new(base.clone()),
                index,
            },
            ty: ty.clone(),
        };

        let function = self.function_for(&name.text, &base.ty);
        if let Some(function) = function.filter(|_| !self.is_trying && ty != Type::Error) {
            // To find out what works, both are tried on a copy. In there, calls
            // like this one are not tried again, or deeply nested ones would
            // take forever.
            let works = |body: &Self, call: &dyn Fn(&mut Self)| {
                let mut copy = body.clone();
                copy.is_trying = true;
                call(&mut copy);
                copy.reports.count == body.reports.count
            };
            let field_works = holds_function
                && works(self, &|body| {
                    body.call_value(callee.clone(), args, span);
                });
            let function_works = !field_works
                && works(self, &|body| {
                    body.call_function_on(function, base.clone(), args, span);
                });
            if function_works {
                let one = globals.one(&ty);
                let mut error = errors::field_over_function(
                    &name.text,
                    name.span,
                    &of.name,
                    &one,
                    holds_function,
                );
                let mut values = vec![self.code(base.span)];
                values.extend(args.iter().map(|arg| self.code(arg.span)));
                let call = format!("{}({})", name.text, values.join(", "));
                error = error.with_fix(
                    "to call the function, write it in front",
                    vec![Edit::new(span, call)],
                );
                self.reports.add(error);
                // Go on as if the fix had been made.
                return self.call_function_on(function, base, args, span);
            }
        }
        if !holds_function && ty != Type::Error {
            let error = errors::field_not_callable(&name.text, name.span, &globals.one(&ty));
            let error = match args.is_empty() {
                true => error.with_fix(
                    "to read the field, leave out the `( )`",
                    vec![Edit::new(Span::new(name.span.end, span.end), "")],
                ),
                false => {
                    error.with_help("to read the field, leave out the `( )` and what is in them")
                }
            };
            self.reports
                .add(error.with_label(of.fields[index].span, "it is declared here"));
            return self.broken_call(args, span);
        }
        self.call_value(callee, args, span)
    }

    // Methods.

    fn call_method(
        &mut self,
        info: &'static MethodInfo,
        receiver: Expr,
        args: &[ast::Expr],
        name_span: Span,
        span: Span,
    ) -> Expr {
        let of = self.look(&receiver.ty);
        let unknowns = &mut self.unknowns;
        let (params, result) = info.types(&of, || unknowns.fresh(Origin::Other, span));
        // What matters is the items, except for printing, which prints it all.
        let item = match info.needs {
            Needs::Printing => of.clone(),
            _ => of.parts().first().map_or(of.clone(), |&item| item.clone()),
        };
        self.needs(info.needs, &item, &receiver, name_span);

        let shown = self.globals.show(&self.unknowns.fill(&of));
        let wants = params.into_iter().map(|param| {
            let one = self.globals.one(&self.unknowns.fill(&param));
            let text = format!("`{}` on {shown} takes {one}.", info.name);
            // A value that goes into an array or a map has to fit the others.
            let decider = match &of {
                Type::Array(item) if **item == param => Decider::First {
                    what: "items of an array",
                },
                Type::Map(key, _) if **key == param => Decider::First {
                    what: "keys of a map",
                },
                Type::Map(_, value) if **value == param => Decider::First {
                    what: "values of a map",
                },
                _ => Decider::Other,
            };
            Want {
                ty: param,
                why: Why::general(text).decided_by(decider),
            }
        });
        let wants: Vec<Want> = wants.collect();
        let params = (wants.iter()).map(|want| self.unknowns.fill(&want.ty));
        let callee = Callee {
            name: format!("`{}`", info.name),
            declared: None,
            params: params.map(|ty| self.globals.one(&ty)).collect(),
        };
        let args = self.args(&callee, &wants, 0, args, span);
        let method = info.method;
        let kind = match info.changes {
            false => ExprKind::CallMethod {
                method,
                receiver: Box::new(receiver),
                args,
            },
            true => match self.changed_place(receiver, info.name) {
                Some(place) => ExprKind::ChangeInPlace {
                    method,
                    place,
                    args,
                },
                // The type of the result is known, even if this is wrong.
                None => ExprKind::Unit,
            },
        };
        Expr {
            kind,
            ty: result,
            span,
        }
    }

    /// The place that a method such as `push` changes. `None` if it can't
    /// change, which is then reported.
    fn changed_place(&mut self, receiver: Expr, method: &str) -> Option<Place> {
        let Expr { kind, ty, span } = receiver;
        match kind {
            ExprKind::Local(local) => {
                self.change_of_variable(local.0, span);
                Some(Place {
                    local,
                    steps: Vec::new(),
                    ty,
                    span,
                })
            }
            ExprKind::Field { base, index } => {
                if let Type::MapEntry(..) = self.look(&base.ty) {
                    self.reports.add(errors::entry_change(span));
                    return None;
                }
                let mut place = self.changed_place(*base, method)?;
                place.add(StepKind::Field(index), ty, span);
                Some(place)
            }
            ExprKind::Index { base, index } => {
                let is_map = matches!(self.look(&base.ty), Type::Map(..));
                let mut place = self.changed_place(*base, method)?;
                let kind = match is_map {
                    true => StepKind::Key(*index),
                    false => StepKind::Index(*index),
                };
                place.add(kind, ty, span);
                Some(place)
            }
            _ if ty == Type::Error => None,
            _ => {
                self.reports.add(errors::change_of_nothing(method, span));
                None
            }
        }
    }

    // Functions that every program has.

    /// `print` and the like as a value.
    pub(super) fn built_in_value(&mut self, function: BuiltIn, span: Span) -> Expr {
        if function == BuiltIn::Panic {
            // It gives nothing back, so it fits where a function with any
            // result is wanted. Each use has to settle on one result type,
            // because a backend stores functions by their exact types.
            let result = self.unknowns.fresh(Origin::Nothing, span);
            return Expr {
                kind: ExprKind::BuiltIn(function),
                ty: Type::Function(vec![Type::String], Box::new(result)),
                span,
            };
        }
        let any = self.unknowns.fresh(Origin::Other, span);
        let (params, result) = function.types(any.clone());
        let value = Expr {
            kind: ExprKind::BuiltIn(function),
            ty: Type::Function(params, Box::new(result)),
            span,
        };
        self.needs(function.needs(), &any, &value, span);
        value
    }

    /// `first` is the value before the dot, as in `"hello".print()`.
    pub(super) fn call_built_in(
        &mut self,
        function: BuiltIn,
        first: Option<Expr>,
        args: &[ast::Expr],
        name_span: Span,
        span: Span,
    ) -> Expr {
        let name = function.name();
        let any = self.unknowns.fresh(Origin::Other, span);
        let (params, result) = function.types(any.clone());
        let mut wants: Vec<Want> = (params.into_iter())
            .map(|ty| {
                let text = match function {
                    BuiltIn::Panic => "`panic` takes a message, which is a String.",
                    _ => "Both values need to have the same type.",
                };
                Want {
                    ty,
                    why: Why::general(text),
                }
            })
            .collect();
        let callee = Callee {
            name: format!("`{name}`"),
            declared: None,
            params: Vec::new(),
        };
        let mut values = Vec::new();
        if let Some(first) = first {
            values.push(self.fit(first, &wants.remove(0)));
        }
        let skipped = values.len();
        values.extend(self.args(&callee, &wants, skipped, args, span));
        if let Some(value) = values.first().cloned() {
            match function.needs() {
                Needs::Printing => {
                    for value in &values {
                        self.needs(Needs::Printing, &value.ty, value, value.span);
                    }
                }
                needs => self.needs(needs, &any, &value, name_span),
            }
        }
        Expr {
            kind: ExprKind::CallBuiltIn {
                function,
                args: values,
            },
            ty: result,
            span,
        }
    }

    // Conditions on types.

    /// Takes note of what has to be true for `ty`. `value` is what the type
    /// belongs to, and `span` the code that needs it.
    pub(super) fn needs(&mut self, needs: Needs, ty: &Type, value: &Expr, span: Span) {
        match needs {
            Needs::Nothing => {}
            // This can also decide a type that is still unknown.
            Needs::Text => {
                if self.unknowns.unify(ty, &Type::String, span).is_err() {
                    let one = self.globals.one(&self.unknowns.fill(&value.ty));
                    let error = errors::wrong_items(self.code(span), span, &one);
                    let convert = ".map(fn(item) { item.to_string() })";
                    self.reports.add(
                        error
                            .with_explanation("It joins Strings, and needs an Array<String>.")
                            .with_fix(
                                "turn each item into text first",
                                vec![Edit::new(Span::at(value.span.end), convert)],
                            ),
                    );
                }
            }
            Needs::Printing | Needs::Equality | Needs::Order | Needs::Numbers | Needs::Keys => {
                self.later.push(Later::Needs {
                    needs,
                    span,
                    ty: ty.clone(),
                });
            }
        }
    }

    pub(super) fn check_needs(&mut self, needs: Needs, span: Span, ty: &Type) {
        let ty = self.unknowns.fill(ty);
        if ty.is_settled() || matches!(ty, Type::Unknown(_)) {
            return;
        }
        let globals = self.globals;
        let one = globals.one(&ty);
        match needs {
            Needs::Nothing | Needs::Text => {}
            Needs::Printing => {
                if !globals.can_print(&ty) {
                    let is_function = matches!(ty, Type::Function(..));
                    let error = errors::print_function(span, &one, is_function);
                    self.reports.add(match ty {
                        Type::Struct(_) | Type::Enum(_) => error.with_help(format!(
                            "say how it looks as text: `fn to_string(value: {}) -> String`",
                            globals.show(&ty)
                        )),
                        Type::Function(..) => error,
                        _ => error.with_help("print the parts that are not functions, one by one"),
                    });
                }
            }
            Needs::Equality => {
                if globals.has_function(&ty) {
                    self.reports.add(errors::compare_functions(span, &one));
                }
            }
            Needs::Order => {
                if !works_on(ast::BinaryOp::Less, &ty) {
                    let all = globals.one(&Type::Array(Box::new(ty)));
                    let error = errors::wrong_items(self.code(span), span, &all);
                    self.reports.add(
                        error
                            .with_explanation("Only numbers and Strings have an order.")
                            .with_help(
                                "say which of two items comes first: \
                                 `sorted_by(fn(a, b) { a.name < b.name })`",
                            ),
                    );
                }
            }
            Needs::Keys => {
                if !ty.is_key() {
                    self.reports
                        .join(format!("key {one}"), errors::bad_key(span, &one));
                }
            }
            Needs::Numbers => {
                if !works_on(ast::BinaryOp::Subtract, &ty) {
                    let error = errors::wrong_items(self.code(span), span, &one);
                    let error = error.with_explanation("It works on two Ints or two Floats.");
                    self.reports.add(match ty {
                        Type::String => error.with_help(
                            "Strings can be compared with `<` and `>`: `if a > b { a } else { b }`",
                        ),
                        _ => error,
                    });
                }
            }
        }
    }

    // Messages.

    fn report_unknown_method(&mut self, base: &Expr, ty: &Type, name: &Name) {
        let globals = self.globals;
        if globals.lost.contains(&name.text) {
            return;
        }
        let ty = self.unknowns.fill(ty);
        let shown = globals.show(&ty);
        let mut error = errors::unknown_method(&shown, &name.text, name.span);
        if let ExprKind::Local(id) = base.kind {
            error = error.with_context(self.variables[id.0].span);
        }

        let methods: Vec<&str> = methods_of(&ty).map(|info| info.name).collect();
        let mut names = methods.clone();
        if let Type::Struct(id) = ty {
            let fields = globals.structs[id.0].fields.iter();
            names.extend(fields.map(|field| field.name.as_str()));
        }
        let functions = globals.values.keys().map(String::as_str);
        names.extend(functions.filter(|name| self.function_for(name, &ty).is_some()));
        let foreign = foreign_method(&name.text).and_then(|names| {
            let mut names = names.iter().copied();
            names.find(|name| methods.contains(name))
        });
        let inner = match &ty {
            Type::Option(inner) | Type::Result(inner, _) => Some(inner),
            _ => None,
        };

        if let Some(id) = self.find_variable(&name.text)
            && let Type::Function(..) = self.look(&self.variables[id.0].ty)
        {
            error = error.with_help(format!(
                "`{0}` is a variable, so write it in front: `{0}({1})`",
                name.text,
                self.code(base.span)
            ));
        } else if let Some(id) = globals.function_called(&name.text) {
            let function = &globals.functions[id.0];
            if let Some(first) = function.params.first() {
                let one = globals.one(&first.ty);
                error = error
                    .with_label(first.ty_span, format!("the function takes {one} first"))
                    .with_explanation(format!(
                        "There is a function called `{}`, but its first parameter has \
                         another type.",
                        name.text
                    ))
                    .with_help(format!(
                        "use it on {one}, or write a function with another name for {}",
                        globals.one(&ty)
                    ));
            }
        } else if let Some(better) = foreign.or_else(|| similar(&name.text, names)) {
            // Reading a number can fail, and that shows in the type. Without
            // a word about it, the next message would be a surprise.
            if ty == Type::String && better.starts_with("parse_") && foreign.is_some() {
                let number = match better {
                    "parse_int" => "Int",
                    _ => "Float",
                };
                error = error.with_explanation(format!(
                    "Not every text spells a number, so `{better}` gives an \
                     Option<{number}>: `None` if the text isn't one."
                ));
            }
            error = errors::did_you_mean(error, name.span, better);
        } else if let Some(inner) = inner
            && methods_of(inner).any(|info| info.name == name.text)
        {
            error = error.with_help(format!(
                "{} has this method. Get the value out first, with `match`, `?` or `map`",
                globals.show(inner)
            ));
        } else if !methods.is_empty() && methods.len() <= 6 {
            let methods: Vec<String> = methods.iter().map(|name| format!("`{name}`")).collect();
            error = error.with_help(match &methods[..] {
                [only] => format!("its only method is {only}"),
                methods => format!("its methods are {}", errors::listed(methods)),
            });
        }
        self.reports.join(format!("{shown}.{}", name.text), error);
    }

    /// `length(xs)` instead of `xs.length()`. Returns whether it was that.
    pub(super) fn method_as_function(
        &mut self,
        name: &str,
        name_span: Span,
        args: &[ast::Expr],
        values: &[Expr],
        span: Span,
    ) -> bool {
        let ([first, rest @ ..], Some(value)) = (args, values.first()) else {
            return false;
        };
        let ty = self.look(&value.ty);
        if !methods_of(&ty).any(|info| info.name == name) {
            return false;
        }
        let error = errors::method_as_function(name_span, name);
        let is_simple = matches!(
            first.kind,
            ast::ExprKind::Name(_)
                | ast::ExprKind::String(_)
                | ast::ExprKind::Int(_)
                | ast::ExprKind::Float(_)
                | ast::ExprKind::Array(_)
                | ast::ExprKind::Paren(_)
                | ast::ExprKind::Call { .. }
                | ast::ExprKind::Field { .. }
                | ast::ExprKind::Index { .. }
        );
        let code = self.code(first.span);
        let start = match is_simple {
            true => code.to_string(),
            false => format!("({code})"),
        };
        let rest: Vec<&str> = rest.iter().map(|arg| self.code(arg.span)).collect();
        let call = format!("{start}.{name}({})", rest.join(", "));
        let fix = vec![Edit::new(span, call)];
        self.reports
            .add(error.with_fix("write the value first, and then a dot", fix));
        true
    }
}

impl Place {
    pub(super) fn add(&mut self, kind: StepKind, ty: Type, span: Span) {
        self.ty = ty.clone();
        self.span = span;
        self.steps.push(Step { kind, ty, span });
    }
}
