//! Patterns.

use crate::ast::*;

use super::doc::Doc;
use super::rows::list;
use super::{Formatter, concat};

impl Formatter<'_> {
    pub(super) fn pattern(&mut self, pattern: &Pattern) -> Doc {
        match &pattern.kind {
            PatternKind::Wildcard => Doc::text("_"),
            PatternKind::Name(name) => Doc::text(name),
            PatternKind::Bool(value) => Doc::text(value.to_string()),
            PatternKind::String(_) => Doc::text(self.slice(pattern.span)),
            // Numbers stay as they are written. Only spaces inside go away,
            // as in `- 1` or `1 .. 10`.
            PatternKind::Int(_) | PatternKind::Range { .. } => Doc::text(
                self.slice(pattern.span)
                    .split_whitespace()
                    .collect::<String>(),
            ),
            PatternKind::Variant {
                enum_name,
                name,
                args,
            } => {
                let text = Doc::text(match enum_name {
                    Some(enum_name) => format!("{}.{}", enum_name.text, name.text),
                    None => name.text.clone(),
                });
                if args.is_empty() {
                    return text;
                }
                let open = self.token_at(name.span.end);
                let (start, end) = self.inside(open);
                let rows = self.rows(start, end, args, |arg| arg.span, Self::pattern);
                concat([text, list(self.parentheses(open), rows)])
            }
            PatternKind::Struct { name, fields, rest } => {
                let open = self.token_at(name.span.end);
                let (start, end) = self.inside(open);
                let span = |(name, pattern): &(Name, Option<Pattern>)| match pattern {
                    Some(pattern) => name.span.to(pattern.span),
                    None => name.span,
                };
                let rows = self.rows(
                    start,
                    end,
                    fields,
                    span,
                    |f, (name, pattern)| match pattern {
                        Some(pattern) => {
                            concat([Doc::text(format!("{}: ", name.text)), f.pattern(pattern)])
                        }
                        None => Doc::text(&name.text),
                    },
                );
                let brackets = self.braces(open, rest.then_some(".."));
                concat([Doc::text(format!("{} ", name.text)), list(brackets, rows)])
            }
            PatternKind::Or(sides) => {
                let mut sides = sides.iter();
                let first = sides.next().map(|side| self.pattern(side));
                let mut rest = Vec::new();
                for side in sides {
                    rest.push(Doc::Line);
                    rest.push(Doc::text("| "));
                    rest.push(self.pattern(side));
                }
                Doc::group(concat(first.into_iter().chain([Doc::indent(concat(rest))])))
            }
            // Can't be in a program without mistakes.
            PatternKind::Error => Doc::text(self.slice(pattern.span)),
        }
    }
}
