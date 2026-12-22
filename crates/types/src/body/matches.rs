//! `match` and its patterns.

use std::collections::HashMap;

use nawia_diagnostics::{Diagnostic, Edit, Span};
use nawia_syntax::ast::{self, Name, PatternKind};

use super::control::Branches;
use super::unused::Place;
use super::{Body, Later, Variable, VariableKind, Want, Why};
use crate::declarations::{Owner, VariantRef};
use crate::exhaustive::{Example, Table};
use crate::infer::Origin;
use crate::notes::What;
use crate::tree::{Arm, Expr, ExprKind, Pattern};
use crate::{LocalId, Type, errors};

/// The names that a pattern gives to parts of the value.
type Names = Vec<(Name, LocalId)>;

impl Body<'_> {
    pub(super) fn match_expr(
        &mut self,
        subject: &ast::Expr,
        arms: &[ast::Arm],
        want: Option<&Want>,
        span: Span,
    ) -> Expr {
        let head = Span::new(span.start, subject.span.end);
        let subject = self.expr(subject, None);
        let mut cases = Cases {
            head,
            ty: subject.ty.clone(),
            arms: Vec::new(),
        };
        let mut is_broken = self.look(&subject.ty).is_settled();
        let one = self.globals.one(&self.unknowns.fill(&subject.ty));
        let of_subject = Want {
            ty: subject.ty.clone(),
            why: Why::new(subject.span, format!("this is {one}")),
        };
        let mut branches = Branches::new(want);
        let mut typed = Vec::new();
        for arm in arms {
            self.scopes.push(HashMap::new());
            let mut names = Names::new();
            let mistakes = self.reports.count;
            let pattern = self.pattern(&arm.pattern, &of_subject, &mut names);
            self.report_repeated_names(&names);
            is_broken |= self.reports.count > mistakes || has_error(&arm.pattern);
            cases.arms.push(Case::new(arm, &pattern));
            for (name, id) in names {
                let scope = self.scopes.last_mut().expect("it was added above");
                scope.insert(name.text, id);
            }
            let guard = (arm.guard.as_ref()).map(|guard| self.condition(guard, "a `match` arm"));
            let body = match branches.want.clone() {
                Some(want) if want.drops_values(self) => {
                    self.unused_value(&arm.body, Some(&want.why), Place::Arm)
                }
                want => self.expr(&arm.body, want.as_ref()),
            };
            branches.add(self, &body.ty, body.span);
            self.scopes.pop();
            typed.push(Arm {
                pattern,
                guard,
                body,
            });
        }
        // A pattern with a mistake may be the one that is missing.
        if !is_broken {
            self.later.push(Later::Match(cases));
        }
        Expr {
            kind: ExprKind::Match {
                subject: Box::new(subject),
                arms: typed,
            },
            ty: branches.finish(),
            span,
        }
    }

    fn report_repeated_names(&mut self, names: &Names) {
        let mut seen: HashMap<&str, Span> = HashMap::new();
        for (name, _) in names {
            match seen.get(name.text.as_str()) {
                Some(&first) => {
                    let error = errors::name_twice_in_pattern(&name.text, name.span, first);
                    self.reports.add(error);
                }
                None => {
                    seen.insert(&name.text, name.span);
                }
            }
        }
    }

    /// Checks a pattern against the type of the value that it looks at.
    fn pattern(&mut self, pattern: &ast::Pattern, want: &Want, names: &mut Names) -> Pattern {
        let span = pattern.span;
        match &pattern.kind {
            PatternKind::Wildcard => Pattern::Any,
            PatternKind::Error => {
                self.lost
                    .extend(crate::declarations::words(self.source, span));
                Pattern::Any
            }
            PatternKind::Name(text) => {
                let name = Name {
                    text: text.clone(),
                    span,
                };
                self.pattern_name(name, VariableKind::Pattern, want, names)
            }
            PatternKind::Int(value) => {
                self.fit_pattern(&Type::Int, span, want);
                Pattern::Int(*value)
            }
            PatternKind::Range {
                start,
                end,
                inclusive,
            } => {
                self.fit_pattern(&Type::Int, span, want);
                match (inclusive, end.checked_sub(1)) {
                    (true, _) => Pattern::Range(*start, *end),
                    (false, Some(last)) => Pattern::Range(*start, last),
                    // Nothing is smaller than the smallest Int.
                    (false, None) => Pattern::Range(1, 0),
                }
            }
            PatternKind::String(text) => {
                self.fit_pattern(&Type::String, span, want);
                Pattern::String(text.clone())
            }
            PatternKind::Bool(value) => {
                self.fit_pattern(&Type::Bool, span, want);
                Pattern::Bool(*value)
            }
            PatternKind::Variant {
                enum_name,
                name,
                args,
            } => self.variant_pattern((enum_name.as_ref(), name), args, want, span, names),
            PatternKind::Struct { name, fields, rest } => {
                self.struct_pattern(name, fields, *rest, want, span, names)
            }
            PatternKind::Or(patterns) => self.or_pattern(patterns, want, names),
        }
    }

    fn pattern_name(
        &mut self,
        name: Name,
        kind: VariableKind,
        want: &Want,
        names: &mut Names,
    ) -> Pattern {
        let id = self.add_variable(Variable::new(&name.text, name.span, want.ty.clone(), kind));
        self.note_variable(name.span, id);
        names.push((name, id));
        Pattern::Name(id)
    }

    /// Reports a pattern that can never fit, because it is for another type.
    fn fit_pattern(&mut self, ty: &Type, span: Span, want: &Want) -> bool {
        if self.unknowns.unify(ty, &want.ty, span).is_ok() {
            return true;
        }
        let of_pattern = self.globals.one(&self.unknowns.fill(ty));
        let of_value = self.globals.one(&self.unknowns.fill(&want.ty));
        let error = errors::pattern_type(span, &of_pattern, &of_value);
        let error = match want.why.span {
            Some(span) => error.with_label(span, want.why.text.as_str()),
            None => error,
        };
        self.reports.add(match self.look(&want.ty) {
            Type::Option(_) => error.with_help("for the value in an Option, write `Some(...)`"),
            Type::Result(..) => error.with_help("for the value in a Result, write `Ok(...)`"),
            Type::Float => error.with_help("a Float can't be matched. Use `if` to compare it"),
            ty => match self.patterns_for(&ty) {
                Some(help) => error.with_help(help),
                None => error,
            },
        });
        false
    }

    /// Which patterns fit a value of this type, as advice.
    fn patterns_for(&self, ty: &Type) -> Option<String> {
        let globals = self.globals;
        let name = globals.show(ty);
        Some(match ty {
            Type::Enum(id) => {
                let variants: Vec<String> = (globals.variant_names(Owner::Enum(*id)).iter())
                    .map(|name| format!("`{name}`"))
                    .collect();
                format!(
                    "a pattern for {} is one of its variants: {}",
                    globals.one(ty),
                    errors::listed(&variants)
                )
            }
            Type::Struct(_) => format!("write a pattern with its fields: `{name} {{ ... }}`"),
            Type::Int => "write a number or a range, as in `0` or `1..10`".to_string(),
            Type::String => "write a text in quotes, as in `\"yes\"`".to_string(),
            Type::Bool => "write `true` or `false`".to_string(),
            _ => return None,
        })
    }

    /// Checks the patterns in one that makes no sense. Their names still count
    /// as declared, so that uses of them don't look wrong.
    fn broken_patterns<'p>(
        &mut self,
        patterns: impl Iterator<Item = &'p ast::Pattern>,
        names: &mut Names,
    ) -> Pattern {
        let want = Want {
            ty: Type::Error,
            why: Why::general(""),
        };
        for pattern in patterns {
            self.pattern(pattern, &want, names);
        }
        Pattern::Any
    }

    // Variants.

    fn variant_pattern(
        &mut self,
        (enum_name, name): (Option<&Name>, &Name),
        args: &[ast::Pattern],
        want: &Want,
        span: Span,
        names: &mut Names,
    ) -> Pattern {
        let ty = self.look(&want.ty);
        let owner = match ty {
            Type::Option(_) => Some(Owner::Option),
            Type::Result(..) => Some(Owner::Result),
            Type::Enum(id) => Some(Owner::Enum(id)),
            _ => None,
        };
        let variant = match (owner, enum_name) {
            _ if name.is_missing() || ty == Type::Error => None,
            // The type is known, so the bare name is enough.
            (Some(owner), None) => self.variant_of(owner, name, want),
            _ => self.find_variant(enum_name, name, Some(want)),
        };
        let Some(variant) = variant else {
            return self.broken_patterns(args.iter(), names);
        };
        self.note_variant(enum_name, name, variant);
        let (wants, result) = self.pattern_types(variant, want, span);
        if !self.fit_pattern(&result, span, want) {
            return self.broken_patterns(args.iter(), names);
        }
        if wants.len() != args.len() {
            let declared = self.globals.variant_span(variant);
            let mut error = errors::wrong_pattern_count(&name.text, span, wants.len(), args.len());
            if let Some(declared) = declared {
                error = error.with_label(declared, "it is declared here");
            }
            if args.is_empty() {
                let all = vec!["_"; wants.len()].join(", ");
                let edits = vec![Edit::new(Span::at(span.end), format!("({all})"))];
                error = error.with_fix("write `_` for values that don't matter", edits);
            }
            self.reports.add(error);
            return self.broken_patterns(args.iter(), names);
        }
        let inside = (args.iter().zip(&wants))
            .map(|(arg, want)| self.pattern(arg, want, names))
            .collect();
        Pattern::Variant(variant.index, inside)
    }

    /// Finds a variant of one enum. If another enum has it, that is the
    /// mistake.
    fn variant_of(&mut self, owner: Owner, name: &Name, want: &Want) -> Option<VariantRef> {
        let globals = self.globals;
        let names = globals.variant_names(owner);
        if let Some(index) = names.iter().position(|known| *known == name.text) {
            return Some(VariantRef { owner, index });
        }
        let others = globals.variants.get(&name.text);
        if let Some(other) = others.and_then(|others| others.first()) {
            let of_value = globals.one(&self.unknowns.fill(&want.ty));
            let other = globals.owner_name(other.owner);
            let error = errors::variant_of_other(name.span, &name.text, other, &of_value);
            let error = match want.why.span {
                Some(span) => error.with_label(span, want.why.text.as_str()),
                None => error,
            };
            let wanted = self.unknowns.fill(&want.ty);
            self.reports.add(match self.patterns_for(&wanted) {
                Some(help) => error.with_help(help),
                None => error,
            });
        } else {
            self.report_no_such_variant(name, owner);
        }
        None
    }

    /// The types of the values in a variant, and the type of the whole.
    fn pattern_types(&mut self, variant: VariantRef, want: &Want, span: Span) -> (Vec<Want>, Type) {
        let globals = self.globals;
        let value = || Why::new(want.why.span.unwrap_or(span), want.why.text.as_str());
        let inside = |ty: Type| vec![Want { ty, why: value() }];
        match variant.owner {
            Owner::Enum(id) => {
                let declared = &globals.enums[id.0].variants[variant.index];
                let spans = &globals.type_spans[id.0][variant.index];
                let wants = declared.types.iter().zip(spans).map(|(ty, &span)| Want {
                    ty: ty.clone(),
                    why: Why::new(
                        span,
                        format!("`{}` holds {} here", declared.name, globals.one(ty)),
                    ),
                });
                (wants.collect(), Type::Enum(id))
            }
            Owner::Option => {
                let item = match self.look(&want.ty) {
                    Type::Option(item) => *item,
                    _ => self.unknowns.fresh(Origin::Value, span),
                };
                let ty = Type::Option(Box::new(item.clone()));
                match variant.index {
                    0 => (inside(item), ty),
                    _ => (Vec::new(), ty),
                }
            }
            Owner::Result => {
                let (value, error) = match self.look(&want.ty) {
                    Type::Result(value, error) => (*value, *error),
                    _ => (
                        self.unknowns.fresh(Origin::ValueOfErr, span),
                        self.unknowns.fresh(Origin::ErrorOfOk, span),
                    ),
                };
                let ty = Type::Result(Box::new(value.clone()), Box::new(error.clone()));
                match variant.index {
                    0 => (inside(value), ty),
                    _ => (inside(error), ty),
                }
            }
        }
    }

    // Structs.

    fn struct_pattern(
        &mut self,
        name: &Name,
        fields: &[(Name, Option<ast::Pattern>)],
        rest: bool,
        want: &Want,
        span: Span,
        names: &mut Names,
    ) -> Pattern {
        let id = self.struct_called(name);
        let id = id.filter(|&id| self.fit_pattern(&Type::Struct(id), name.span, want));
        let Some(id) = id else {
            for (field, pattern) in fields {
                match pattern {
                    Some(pattern) => self.broken_patterns([pattern].into_iter(), names),
                    None => {
                        let want = Want {
                            ty: Type::Error,
                            why: Why::general(""),
                        };
                        self.pattern_name(field.clone(), VariableKind::ShortField, &want, names)
                    }
                };
            }
            return Pattern::Any;
        };
        let globals = self.globals;
        let declared = &globals.structs[id.0];
        let mut patterns: Vec<(usize, Pattern)> = Vec::new();
        let mut first_spans: Vec<Option<Span>> = vec![None; declared.fields.len()];
        let mut is_explained = false;
        for (field, pattern) in fields {
            let index = (declared.fields.iter()).position(|known| known.name == field.text);
            let want = match index {
                Some(index) => {
                    let known = &declared.fields[index];
                    let one = globals.one(&known.ty);
                    Want {
                        ty: known.ty.clone(),
                        why: Why::new(known.span, format!("`{}` is {one}", known.name)),
                    }
                }
                None => {
                    is_explained = true;
                    let unused = |name: &&str| !fields.iter().any(|(field, _)| field.text == *name);
                    let known = declared.fields.iter().map(|field| field.name.as_str());
                    let known = known.filter(unused).collect();
                    self.report_unknown_field(field, Type::Struct(id), known);
                    Want {
                        ty: Type::Error,
                        why: Why::general(""),
                    }
                }
            };
            let pattern = match pattern {
                Some(pattern) => {
                    if let Some(index) = index {
                        self.note(field.span, What::Field(id, index));
                    }
                    self.pattern(pattern, &want, names)
                }
                // The name is the field and a new variable at once. An
                // editor shows the variable, which has the same type.
                None => self.pattern_name(field.clone(), VariableKind::ShortField, &want, names),
            };
            let Some(index) = index else {
                continue;
            };
            if let Some(first) = first_spans[index] {
                let error = errors::field_twice_in_pattern(&field.text, field.span, first);
                self.reports.add(error);
                continue;
            }
            first_spans[index] = Some(field.span);
            patterns.push((index, pattern));
        }
        let missing: Vec<&str> = (declared.fields.iter().zip(&first_spans))
            .filter(|(_, span)| span.is_none())
            .map(|(field, _)| field.name.as_str())
            .collect();
        if !rest && !is_explained && !missing.is_empty() {
            let error = errors::missing_in_pattern(name.span, &missing);
            // The `..` goes behind the last field, which may have a comma.
            let inside = self.code(Span::new(span.start, span.end.saturating_sub(1)));
            let end = Span::at(span.start + inside.trim_end().len());
            let dots = match inside.trim_end().chars().next_back() {
                Some(',') => " ..",
                Some('{') => " .. ",
                _ => ", ..",
            };
            self.reports.add(error.with_fix(
                "if the others don't matter, end with `..`",
                vec![Edit::new(end, dots)],
            ));
        }
        Pattern::Struct(patterns)
    }

    // Alternatives.

    /// `A(x) | B(x)`. Each side makes its own variables first. Then those of
    /// the other sides are replaced by those of the first one.
    fn or_pattern(&mut self, patterns: &[ast::Pattern], want: &Want, names: &mut Names) -> Pattern {
        let mut firsts = Names::new();
        let mut typed = Vec::new();
        for (number, pattern) in patterns.iter().enumerate() {
            if number == 0 {
                typed.push(self.pattern(pattern, want, &mut firsts));
                continue;
            }
            let mut others = Names::new();
            let mut alternative = self.pattern(pattern, want, &mut others);
            self.report_repeated_names(&others);
            let mut same = HashMap::new();
            for (name, id) in &others {
                let Some((first, first_id)) = firsts.iter().find(|(n, _)| n.text == name.text)
                else {
                    let error = errors::not_on_both_sides(&name.text, name.span, patterns[0].span);
                    self.reports.add(error);
                    continue;
                };
                same.insert(*id, *first_id);
                self.variables[id.0].twin_of = Some(first_id.0);
                let first_type = self.variables[first_id.0].ty.clone();
                let other_type = self.variables[id.0].ty.clone();
                if self
                    .unknowns
                    .unify(&other_type, &first_type, name.span)
                    .is_err()
                {
                    let here = self.globals.one(&self.unknowns.fill(&other_type));
                    let there = self.globals.one(&self.unknowns.fill(&first_type));
                    let error = errors::other_type_on_other_side(&name.text, name.span, &here);
                    self.reports
                        .add(error.with_label(first.span, format!("here it is {there}")));
                }
            }
            for (name, _) in &firsts {
                if others.iter().all(|(other, _)| other.text != name.text) {
                    let error = errors::not_on_both_sides(&name.text, name.span, pattern.span);
                    self.reports.add(error);
                }
            }
            replace_names(&mut alternative, &same);
            typed.push(alternative);
        }
        names.append(&mut firsts);
        Pattern::Or(typed)
    }
}

/// Whether the parser didn't understand a part of the pattern.
fn has_error(pattern: &ast::Pattern) -> bool {
    match &pattern.kind {
        PatternKind::Error => true,
        PatternKind::Or(patterns) | PatternKind::Variant { args: patterns, .. } => {
            patterns.iter().any(has_error)
        }
        PatternKind::Struct { fields, .. } => {
            (fields.iter()).any(|(_, pattern)| pattern.as_ref().is_some_and(has_error))
        }
        _ => false,
    }
}

fn replace_names(pattern: &mut Pattern, same: &HashMap<LocalId, LocalId>) {
    match pattern {
        Pattern::Name(id) => {
            if let Some(first) = same.get(id) {
                *id = *first;
            }
        }
        Pattern::Variant(_, patterns) | Pattern::Or(patterns) => {
            for pattern in patterns {
                replace_names(pattern, same);
            }
        }
        Pattern::Struct(fields) => {
            for (_, pattern) in fields {
                replace_names(pattern, same);
            }
        }
        Pattern::Any
        | Pattern::Int(_)
        | Pattern::Range(..)
        | Pattern::String(_)
        | Pattern::Bool(_) => {}
    }
}

/// A `match` that is checked again when all types are known.
#[derive(Debug, Clone)]
pub(super) struct Cases {
    /// From the word `match` to the end of the value.
    head: Span,
    /// The type of the value.
    ty: Type,
    arms: Vec<Case>,
}

/// An arm without its code.
#[derive(Debug, Clone)]
struct Case {
    pattern: Pattern,
    /// Where the pattern is, and each side of it if there is a `|`.
    span: Span,
    sides: Vec<Span>,
    /// The whole arm.
    arm: Span,
    has_guard: bool,
}

impl Case {
    fn new(arm: &ast::Arm, pattern: &Pattern) -> Self {
        Case {
            pattern: pattern.clone(),
            span: arm.pattern.span,
            sides: match &arm.pattern.kind {
                PatternKind::Or(sides) => sides.iter().map(|side| side.span).collect(),
                _ => Vec::new(),
            },
            arm: arm.span,
            has_guard: arm.guard.is_some(),
        }
    }
}

impl Body<'_> {
    /// Checks that a `match` covers every case, and that every arm can run.
    pub(super) fn check_cases(&mut self, cases: &Cases) {
        let ty = self.unknowns.fill(&cases.ty);
        let mut table = Table::new(self.globals);
        // An arm with a condition may not run, even if its pattern fits.
        let safe = |cases: &Cases| -> Vec<Pattern> {
            let arms = cases.arms.iter().filter(|arm| !arm.has_guard);
            arms.map(|arm| arm.pattern.clone()).collect()
        };
        let patterns = safe(cases);
        let patterns: Vec<&Pattern> = patterns.iter().collect();
        let missing = match table.missing(&patterns, &ty) {
            Ok(missing) => missing,
            Err(_) => return self.reports.add(errors::too_many_cases(cases.head)),
        };
        if !missing.is_empty() {
            let all: Vec<&Pattern> = cases.arms.iter().map(|arm| &arm.pattern).collect();
            let without_guards = Table::new(self.globals).missing(&all, &ty);
            let is_guard = without_guards.is_ok_and(|missing| missing.is_empty());
            return self.report_missing(cases, &missing, is_guard);
        }
        self.check_arms(cases, &ty);
    }

    fn report_missing(&mut self, cases: &Cases, missing: &[Example], is_guard: bool) {
        let is_open = |example: &Example| example.show(true) != example.show(false);
        let mut names: Vec<String> = Vec::new();
        let mut patterns: Vec<String> = Vec::new();
        for example in missing {
            let name = format!("`{}`", example.show(true));
            if !names.contains(&name) {
                names.push(name);
            }
            let pattern = example.show(false);
            if !patterns.contains(&pattern) {
                patterns.push(pattern);
            }
        }
        let mut error = errors::missing_cases(cases.head, &names, missing.iter().any(is_open));
        if is_guard {
            error = error.with_explanation(
                "An arm with a condition doesn't count, because the condition can be false.",
            );
        }
        let Some(last) = cases.arms.last() else {
            self.reports
                .add(error.with_help("add an arm for each case"));
            return;
        };
        // With many missing cases, one arm for all of them is more likely.
        if patterns.len() > 3 || patterns.iter().any(|pattern| pattern == "_") {
            patterns = vec!["_".to_string()];
        }
        let first = cases.arms[0].arm;
        let before = self.code(Span::new(cases.head.end, first.start));
        let separator = match before.rsplit_once('\n') {
            Some((_, indent)) => format!("\n{indent}"),
            None => " ".to_string(),
        };
        // There may be a comma after the last arm already.
        let after = self.code(Span::new(last.arm.end, self.source.len()));
        let (end, comma) = match after.starts_with(',') {
            true => (last.arm.end + 1, ""),
            false => (last.arm.end, ","),
        };
        let mut code = comma.to_string();
        for (index, pattern) in patterns.iter().enumerate() {
            let arm_end = match separator.contains('\n') || index + 1 < patterns.len() {
                true => ",",
                false => "",
            };
            let body = "panic(\"not written yet\")";
            code.push_str(&format!("{separator}{pattern} => {body}{arm_end}"));
        }
        let message = match patterns.len() {
            1 => "add the missing case. The `panic` is only there until you write the code",
            _ => "add the missing cases. The `panic` is only there until you write the code",
        };
        let edits = vec![Edit::new(Span::at(end), code)];
        self.reports.add(error.with_fix(message, edits));
    }

    /// Warns about arms that can never run.
    fn check_arms(&mut self, cases: &Cases, ty: &Type) {
        let mut table = Table::new(self.globals);
        let mut before: Vec<&Pattern> = Vec::new();
        for (number, case) in cases.arms.iter().enumerate() {
            let sides: Vec<(&Pattern, Span)> = match &case.pattern {
                Pattern::Or(sides) => sides.iter().zip(case.sides.iter().copied()).collect(),
                pattern => vec![(pattern, case.span)],
            };
            let mut useless = Vec::new();
            let mut earlier = before.clone();
            for &(pattern, span) in &sides {
                match table.is_useful(&earlier, pattern, ty) {
                    Ok(true) => {}
                    Ok(false) => useless.push((pattern, span)),
                    // This is only a warning, so it is fine to give up.
                    Err(_) => return,
                }
                earlier.push(pattern);
            }
            let all = useless.len() == sides.len();
            if all {
                useless = vec![(&case.pattern, case.span)];
            }
            for (pattern, span) in useless {
                let is_empty = matches!(pattern, Pattern::Range(first, last) if first > last);
                let warning = errors::useless_arm(span, all, is_empty);
                let catches_all = cases.arms[..number].iter().find(|arm| {
                    !arm.has_guard && matches!(arm.pattern, Pattern::Any | Pattern::Name(_))
                });
                let warning = match catches_all {
                    Some(arm) if !is_empty => {
                        let warning = warning.with_label(arm.span, "this already fits everything");
                        // Nobody uses `none` if it was meant to be `None`.
                        if let Pattern::Name(id) = arm.pattern {
                            self.variables[id.0].is_used = true;
                        }
                        self.with_meant_variant(warning, arm, ty)
                    }
                    _ => warning,
                };
                let warning = match (warning.help.is_empty(), all) {
                    (false, _) => warning,
                    (true, true) => warning
                        .with_help("remove this arm, or move it above the one that covers it"),
                    (true, false) => warning.with_help("remove this side of the `|`"),
                };
                self.reports.add(warning);
            }
            if !case.has_guard {
                before.push(&case.pattern);
            }
        }
    }

    /// `none => ...` is a new variable, but was probably meant to be `None`.
    fn with_meant_variant(&self, warning: Diagnostic, arm: &Case, ty: &Type) -> Diagnostic {
        let owner = match ty {
            Type::Option(_) => Owner::Option,
            Type::Result(..) => Owner::Result,
            Type::Enum(id) => Owner::Enum(*id),
            _ => return warning,
        };
        let name = self.code(arm.span);
        let variants = self.globals.variant_names(owner);
        match (variants.into_iter()).find(|variant| variant.eq_ignore_ascii_case(name)) {
            Some(variant) => warning.with_fix(
                format!("`{name}` is a new variable. Did you mean the variant `{variant}`?"),
                vec![Edit::new(arm.span, variant)],
            ),
            None => warning,
        }
    }
}
