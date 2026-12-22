//! Expressions.

use crate::ast::*;

use super::doc::Doc;
use super::items::Shape;
use super::rows::{Brackets, Rows, list, stack};
use super::{Formatter, concat};

impl Formatter<'_> {
    pub(super) fn expr(&mut self, expr: &Expr) -> Doc {
        match &expr.kind {
            // Numbers stay as they are written: `1_000`, `0xff`, `2.5e-3`.
            // The smallest Int is the only one with its sign inside.
            ExprKind::Int(_) | ExprKind::Float(_) => {
                Doc::text(self.slice(expr.span).split_whitespace().collect::<String>())
            }
            ExprKind::String(parts) => Doc::text(self.string(expr, parts)),
            ExprKind::Bool(value) => Doc::text(value.to_string()),
            ExprKind::Unit => Doc::text("()"),
            ExprKind::Name(name) => Doc::text(name),
            ExprKind::Variant { enum_name, name } => Doc::text(match enum_name {
                Some(enum_name) => format!("{}.{}", enum_name.text, name.text),
                None => name.text.clone(),
            }),
            ExprKind::Struct { name, fields } => {
                let open = self.token_at(name.span.end);
                let (start, end) = self.inside(open);
                let span = |(name, value): &(Name, Expr)| name.span.to(value.span);
                let rows = self.rows(start, end, fields, span, |f, (name, value)| {
                    concat([Doc::text(format!("{}: ", name.text)), f.expr(value)])
                });
                let name = Doc::text(format!("{} ", name.text));
                concat([name, list(self.braces(open, None), rows)])
            }
            ExprKind::Array(items) => {
                let open = self.token_at(expr.span.start);
                let (start, end) = self.inside(open);
                let rows = self.rows(start, end, items, |item| item.span, Self::expr);
                list(self.square_brackets(open), rows)
            }
            ExprKind::Map(entries) => {
                let open = self.token_at(expr.span.start);
                let (start, end) = self.inside(open);
                let span = |(key, value): &(Expr, Expr)| key.span.to(value.span);
                let rows = self.rows(start, end, entries, span, |f, (key, value)| {
                    concat([f.expr(key), Doc::text(": "), f.expr(value)])
                });
                // The `:` of an empty map has to stay, also next to a comment.
                let tail = entries.is_empty().then_some(":");
                let brackets = Brackets {
                    tail,
                    ..self.square_brackets(open)
                };
                list(brackets, rows)
            }
            ExprKind::Paren(inner) => Doc::group(concat([
                Doc::text("("),
                Doc::indent(concat([Doc::Soft, self.expr(inner)])),
                Doc::Soft,
                Doc::text(")"),
            ])),
            ExprKind::Unary { op, operand } => {
                // `- -a` must not become `--a`, which is not Nawia.
                let is_minus = |expr: &Expr| match &expr.kind {
                    ExprKind::Unary { op, .. } => *op == UnaryOp::Negate,
                    ExprKind::Int(value) => *value < 0,
                    _ => false,
                };
                let sign = match *op == UnaryOp::Negate && is_minus(operand) {
                    true => "- ",
                    false => op.symbol(),
                };
                concat([Doc::text(sign), self.expr(operand)])
            }
            ExprKind::Binary { op, .. } => self.binary(expr, *op),
            ExprKind::Call { .. }
            | ExprKind::Index { .. }
            | ExprKind::Field { .. }
            | ExprKind::Try(_) => self.chain(expr, false),
            ExprKind::Block(block) => self.block(block, Shape::Free),
            ExprKind::If { .. } => self.if_chain(expr),
            ExprKind::Match { subject, arms } => {
                let open = self.token_at(subject.span.end);
                let (start, end) = self.inside(open);
                let start_text = concat([Doc::text("match "), self.condition(subject)]);
                let rows = self.rows(start, end, arms, |arm| arm.span, Self::arm);
                if rows.is_empty() {
                    return concat([start_text, Doc::text(" {}")]);
                }
                concat([
                    start_text,
                    Doc::text(" {"),
                    Doc::indent(concat([Doc::Hard, stack(rows, "")])),
                    Doc::Hard,
                    Doc::text("}"),
                ])
            }
            ExprKind::Closure {
                params,
                result,
                body,
            } => {
                let open = self.token_at(expr.span.start) + 1;
                let (start, end) = self.inside(open);
                let span = |(name, ty): &(Name, Option<Type>)| match ty {
                    Some(ty) => name.span.to(ty.span),
                    None => name.span,
                };
                let rows = self.rows(start, end, params, span, |f, (name, ty)| {
                    Doc::text(match ty {
                        Some(ty) => format!("{}: {}", name.text, f.ty(ty)),
                        None => name.text.clone(),
                    })
                });
                let result = match result {
                    Some(ty) => format!(" -> {} ", self.ty(ty)),
                    None => " ".to_string(),
                };
                concat([
                    Doc::text("fn"),
                    list(self.parentheses(open), rows),
                    Doc::text(result),
                    self.block(body, Shape::Free),
                ])
            }
            ExprKind::Return(None) => Doc::text("return"),
            ExprKind::Return(Some(value)) => concat([Doc::text("return "), self.expr(value)]),
            ExprKind::Break => Doc::text("break"),
            ExprKind::Continue => Doc::text("continue"),
            // Can't be in a program without mistakes.
            ExprKind::Error(_) => Doc::text(self.slice(expr.span)),
        }
    }

    fn square_brackets(&self, open: usize) -> Brackets {
        Brackets {
            open: "[",
            close: "]",
            ..self.parentheses(open)
        }
    }

    /// A string stays as it is written, with its escapes. Only the code in
    /// its `{ }` parts is formatted.
    fn string(&mut self, expr: &Expr, parts: &[StringPart]) -> String {
        let whole = self.slice(expr.span).to_string();
        let mut out = String::new();
        let mut done = expr.span.start;
        for part in parts {
            let StringPart::Code(code) = part else {
                continue;
            };
            // The braces are the first characters around the code that are
            // not spaces.
            let before = self.source.get(done..code.span.start).unwrap_or("");
            let after = self.source.get(code.span.end..expr.span.end).unwrap_or("");
            let (Some(text), Some(close)) = (before.trim_end().strip_suffix('{'), after.find('}'))
            else {
                return whole;
            };
            if !after[..close].trim().is_empty() {
                return whole;
            }
            // A string is on one line, so its code has to stay on one too.
            let Some(code_text) = self.expr(code).on_one_line() else {
                return whole;
            };
            out.push_str(text);
            out.push('{');
            out.push_str(&code_text);
            done = code.span.end + close;
        }
        out.push_str(self.source.get(done..expr.span.end).unwrap_or(""));
        out
    }

    /// `a + b - c`. Operators of the same strength are one group, so that
    /// they all break or none does. A line ends after its operator, because a
    /// line that starts with `-` would be a new statement.
    fn binary(&mut self, expr: &Expr, op: BinaryOp) -> Doc {
        let level = strength(op);
        let mut rights = Vec::new();
        let mut first = expr;
        while let ExprKind::Binary {
            op, left, right, ..
        } = &first.kind
        {
            if strength(*op) != level {
                break;
            }
            rights.push((*op, &**right));
            first = left;
        }
        let first = self.expr(first);
        let mut rest = Vec::new();
        for (op, right) in rights.into_iter().rev() {
            rest.push(Doc::text(format!(" {}", op.symbol())));
            rest.push(Doc::Line);
            rest.push(self.expr(right));
        }
        Doc::operators(first, concat(rest))
    }

    /// Everything that hangs on a value with dots and brackets:
    /// `people.filter(is_adult).map(name)[0]?`. With `deeper`, the lines of
    /// its calls move one more step to the right, away from a block below.
    pub(super) fn chain(&mut self, expr: &Expr, deeper: bool) -> Doc {
        // From the outside in, the last step comes first.
        let mut steps = Vec::new();
        let mut links = Vec::new();
        let mut head = expr;
        loop {
            match &head.kind {
                ExprKind::Call { callee, args } => {
                    steps.push(Step::Call(callee.span.end, args));
                    head = callee;
                }
                ExprKind::Index { base, index } => {
                    steps.push(Step::Index(index));
                    head = base;
                }
                ExprKind::Try(inner) => {
                    steps.push(Step::Try(head.span.end));
                    head = inner;
                }
                ExprKind::Field { base, name } => {
                    steps.reverse();
                    links.push((name, std::mem::take(&mut steps)));
                    head = base;
                }
                _ => break,
            }
        }
        steps.reverse();
        links.reverse();

        let is_call = |steps: &[Step]| matches!(steps.first(), Some(Step::Call(..)));
        let dots: Vec<usize> = (links.iter())
            .map(|(name, _)| self.token_at(name.span.start).saturating_sub(1))
            .collect();
        let calls = links.iter().filter(|(_, steps)| is_call(steps)).count();
        // The writer put a call on a new line, so each call gets one.
        let is_spread = (links.iter().zip(&dots))
            .any(|((_, steps), &dot)| is_call(steps) && self.starts_line(dot));
        // Two calls stay together, unless the first one holds a closure: then
        // the line is long, and it reads better with a call on each line.
        let has_closure = |steps: &[Step]| match steps.first() {
            Some(Step::Call(_, args)) => args
                .iter()
                .any(|arg| matches!(arg.kind, ExprKind::Closure { .. })),
            _ => false,
        };
        let closure_before_last = (links.iter().rev().skip(1)).any(|(_, steps)| has_closure(steps));
        let can_break = calls >= 3 || is_spread || (calls == 2 && closure_before_last);

        let mut docs = vec![self.expr(head)];
        let mut end = head.span.end;
        docs.extend(self.steps(&steps, &mut end));
        let mut rest = Vec::new();
        for ((name, steps), dot) in links.iter().zip(dots) {
            if can_break && is_call(steps) {
                rest.extend(self.comments_between(end, self.start_of(dot)));
                rest.push(Doc::Soft);
            }
            rest.push(Doc::text(format!(".{}", name.text)));
            end = name.span.end;
            rest.extend(self.steps(steps, &mut end));
        }
        match can_break {
            true => {
                let rest = Doc::indent(concat(rest));
                docs.push(match deeper {
                    true => Doc::indent(rest),
                    false => rest,
                });
                Doc::group_if(concat(docs), is_spread)
            }
            false => {
                docs.extend(rest);
                concat(docs)
            }
        }
    }

    /// The calls, indexes and `?` behind one name. `end` follows along to
    /// where the code that is done ends.
    fn steps(&mut self, steps: &[Step], end: &mut usize) -> Vec<Doc> {
        let mut docs = Vec::new();
        for step in steps {
            match *step {
                Step::Call(callee_end, args) => {
                    let open = self.token_at(callee_end);
                    docs.push(self.arguments(open, args));
                    *end = self.inside(open).1 + 1;
                }
                Step::Index(index) => {
                    docs.push(Doc::group(concat([
                        Doc::text("["),
                        Doc::indent(concat([Doc::Soft, self.expr(index)])),
                        Doc::Soft,
                        Doc::text("]"),
                    ])));
                    *end = index.span.end + 1;
                }
                Step::Try(try_end) => {
                    docs.push(Doc::text("?"));
                    *end = try_end;
                }
            }
        }
        docs
    }

    /// The values of a call, in their parentheses.
    fn arguments(&mut self, open: usize, args: &[Expr]) -> Doc {
        let (start, end) = self.inside(open);
        let rows = self.rows(start, end, args, |arg| arg.span, Self::expr);
        let brackets = self.parentheses(open);
        // One plain value can't be split, so a new line for it would only
        // make the code longer.
        if let ([arg], [row], false) = (args, &rows.rows[..], brackets.broken)
            && is_plain(arg)
            && !rows.has_comments()
        {
            return concat([Doc::text("("), row.doc.clone(), Doc::text(")")]);
        }
        let hugged = match brackets.broken || rows.has_comments() {
            true => None,
            false => hugged(args, &rows),
        };
        let expanded = list(brackets, rows);
        match hugged {
            Some((head, last)) => Doc::Choice {
                head: Box::new(head),
                last: Box::new(last),
                expanded: Box::new(expanded),
            },
            None => expanded,
        }
    }

    /// `if a { b } else if c { d } else { e }`. Either every block is on the
    /// line of its `if`, or none is.
    fn if_chain(&mut self, expr: &Expr) -> Doc {
        let mut branches = Vec::new();
        let mut last = None;
        let mut current = expr;
        while let ExprKind::If {
            condition,
            then,
            otherwise,
        } = &current.kind
        {
            branches.push((condition, then));
            match otherwise.as_deref() {
                Some(next) => match &next.kind {
                    ExprKind::Block(block) => {
                        last = Some(block);
                        break;
                    }
                    _ => current = next,
                },
                None => break,
            }
        }
        let is_short = (branches.iter().map(|(_, then)| *then))
            .chain(last)
            .all(|block| self.is_on_one_line(block));
        let shape = match is_short {
            true => Shape::Shared,
            false => Shape::Open,
        };
        let mut docs = Vec::new();
        for (index, (condition, then)) in branches.into_iter().enumerate() {
            if index > 0 {
                docs.push(Doc::text(" else "));
            }
            docs.push(Doc::text("if "));
            docs.push(self.condition(condition));
            docs.push(Doc::text(" "));
            docs.push(self.block(then, shape));
        }
        if let Some(block) = last {
            docs.push(Doc::text(" else "));
            docs.push(self.block(block, shape));
        }
        match shape {
            Shape::Shared => Doc::whole_group_if(concat(docs), false),
            _ => Doc::group(concat(docs)),
        }
    }

    fn arm(&mut self, arm: &Arm) -> Doc {
        let mut docs = vec![self.pattern(&arm.pattern)];
        if let Some(guard) = &arm.guard {
            docs.push(Doc::text(" if "));
            docs.push(self.condition(guard));
        }
        docs.push(Doc::text(" => "));
        docs.push(self.expr(&arm.body));
        // A block ends its arm clearly enough.
        if !matches!(arm.body.kind, ExprKind::Block(_)) {
            docs.push(Doc::text(","));
        }
        concat(docs)
    }
}

/// One thing behind a value or a name in a chain. The offsets say where it
/// is in the source.
#[derive(Clone, Copy)]
enum Step<'a> {
    /// `(a, b)`, with the end of what is called.
    Call(usize, &'a [Expr]),
    /// `[i]`
    Index(&'a Expr),
    /// `?`, with its own end.
    Try(usize),
}

/// A value that is one word, number or string.
fn is_plain(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::String(_)
            | ExprKind::Bool(_)
            | ExprKind::Unit
            | ExprKind::Name(_)
            | ExprKind::Variant { .. }
    )
}

/// How strongly an operator binds, as in the table of SPEC §5.
fn strength(op: BinaryOp) -> u8 {
    use BinaryOp::*;
    match op {
        Multiply | Divide | Remainder => 6,
        Add | Subtract => 5,
        Less | LessEqual | Greater | GreaterEqual | Equal | NotEqual => 4,
        And => 3,
        Or => 2,
    }
}

/// The form of a call whose last value opens on the first line:
///
/// ```text
/// words.each(fn(word) {
///   print(word)
/// })
/// ```
///
/// It is for a closure or a block at the end, and for a list or a struct
/// that is the only value. Returns the part up to the last value, and the
/// last value with the closing parenthesis.
fn hugged(args: &[Expr], rows: &Rows) -> Option<(Doc, Doc)> {
    let (last, others) = args.split_last()?;
    let is_closure = |arg: &Expr| matches!(arg.kind, ExprKind::Closure { .. });
    let fits_here = match &last.kind {
        ExprKind::Closure { .. } => !others.iter().any(is_closure),
        ExprKind::Block(_) | ExprKind::Match { .. } | ExprKind::If { .. } => true,
        ExprKind::Array(_) | ExprKind::Map(_) | ExprKind::Struct { .. } => others.is_empty(),
        _ => false,
    };
    let (last, others) = rows.rows.split_last()?;
    if !fits_here || others.iter().any(|row| row.doc.is_broken()) {
        return None;
    }
    let last = match last.doc.is_broken() {
        true => last.doc.clone(),
        false => last.doc.opened()?,
    };
    let mut head = vec![Doc::text("(")];
    for row in others {
        head.push(row.doc.clone());
        head.push(Doc::text(", "));
    }
    Some((concat(head), concat([last, Doc::text(")")])))
}
