//! Finds values that no arm of a `match` fits, and arms that can never run.
//!
//! This is the algorithm from Luc Maranget's paper "Warnings for pattern
//! matching". The arms are the rows of a table, and each column is a part of
//! the value. At the start there is one column: the value itself.
//!
//! ```text
//! Some(0) => ...          Some(0)                  0
//! Some(n) => ...   gives  Some(n)   , for Some:    n     , for None:  (nothing)
//! ```
//!
//! To find a value that is missing, look at the first column and try each way
//! to build such a value, here `Some` and `None`. For each one, keep the rows
//! that fit it, and replace the column by the parts inside. This goes on until
//! no columns are left. If no row is left then either, no arm fits, and the
//! choices on the way there spell out an example.
//!
//! An `Int` can't be tried value by value. But the numbers in the patterns cut
//! the whole range into a few pieces, and inside of a piece all numbers are
//! treated the same. For a `String`, all texts that are in no pattern are the
//! same.

use std::collections::BTreeSet;

use crate::Type;
use crate::declarations::{Globals, Owner};
use crate::tree::Pattern;

type Row<'p> = Vec<&'p Pattern>;

/// How much work is fine for one `match`. Some tables take time that doubles
/// with every column, but nobody writes them by accident.
const MAX_STEPS: usize = 5_000_000;
/// Each column needs a call inside of a call, and the stack is not endless.
const MAX_DEPTH: usize = 300;
/// How many missing cases are collected.
const MAX_EXAMPLES: usize = 20;

/// A value that no arm fits.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Example {
    Any,
    /// One of many numbers or texts.
    Literal(String),
    Bool(bool),
    Variant(String, Vec<Example>),
    Struct(String, Vec<(String, Example)>),
}

impl Example {
    /// The example as a pattern. With `exact`, numbers and texts are there,
    /// and without it `_` stands for them.
    pub fn show(&self, exact: bool) -> String {
        match self {
            Example::Any => "_".to_string(),
            Example::Literal(text) if exact => text.clone(),
            Example::Literal(_) => "_".to_string(),
            Example::Bool(value) => value.to_string(),
            Example::Variant(name, parts) if parts.is_empty() => name.clone(),
            Example::Variant(name, parts) => {
                let parts: Vec<String> = parts.iter().map(|part| part.show(exact)).collect();
                format!("{name}({})", parts.join(", "))
            }
            Example::Struct(name, fields) => {
                let shown: Vec<String> = (fields.iter())
                    .map(|(field, part)| (field, part.show(exact)))
                    .filter(|(_, part)| part != "_")
                    .map(|(field, part)| format!("{field}: {part}"))
                    .collect();
                match (shown.len(), fields.len()) {
                    (0, _) => "_".to_string(),
                    (shown_count, count) if shown_count == count => {
                        format!("{name} {{ {} }}", shown.join(", "))
                    }
                    _ => format!("{name} {{ {}, .. }}", shown.join(", ")),
                }
            }
        }
    }
}

/// A way to build a value.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape<'p> {
    Variant(usize),
    Struct,
    Bool(bool),
    /// All numbers from the first to the last.
    Numbers(i64, i64),
    Text(&'p str),
}

/// The `match` is too complicated to look at all cases.
#[derive(Debug, PartialEq)]
pub(crate) struct TooComplicated;

pub(crate) struct Table<'g> {
    globals: &'g Globals,
    steps: usize,
    depth: usize,
}

impl<'g> Table<'g> {
    pub fn new(globals: &'g Globals) -> Self {
        Table {
            globals,
            steps: 0,
            depth: 0,
        }
    }

    /// Values of type `ty` that none of the patterns fit.
    pub fn missing(
        &mut self,
        patterns: &[&Pattern],
        ty: &Type,
    ) -> Result<Vec<Example>, TooComplicated> {
        let rows = patterns.iter().map(|&pattern| vec![pattern]).collect();
        let examples = self.missing_in(rows, vec![ty.clone()])?;
        Ok(examples.into_iter().flatten().collect())
    }

    /// Whether there is a value that fits `pattern`, but none of those before.
    pub fn is_useful(
        &mut self,
        before: &[&Pattern],
        pattern: &Pattern,
        ty: &Type,
    ) -> Result<bool, TooComplicated> {
        let rows = before.iter().map(|&pattern| vec![pattern]).collect();
        self.is_useful_in(rows, vec![pattern], vec![ty.clone()])
    }

    fn step(&mut self, rows: &[Row]) -> Result<(), TooComplicated> {
        self.steps += 1 + rows.len();
        match self.steps > MAX_STEPS || self.depth > MAX_DEPTH {
            true => Err(TooComplicated),
            false => Ok(()),
        }
    }

    /// Examples with one part for each column.
    fn missing_in(
        &mut self,
        rows: Vec<Row>,
        types: Vec<Type>,
    ) -> Result<Vec<Vec<Example>>, TooComplicated> {
        self.step(&rows)?;
        let Some((ty, rest)) = types.split_first() else {
            return Ok(match rows.is_empty() {
                true => vec![Vec::new()],
                false => Vec::new(),
            });
        };
        let rows = without_alternatives(rows);
        let used = shapes_in(&rows);
        self.depth += 1;
        let mut found = Vec::new();

        // Shapes that no row asks for. Only the rows that take anything fit.
        let unused = self.unused(ty, &used);
        if !unused.is_empty() {
            let others = rows.iter().filter(|row| takes_anything(row[0]));
            let others = others.map(|row| row[1..].to_vec()).collect();
            for example in self.missing_in(others, rest.to_vec())? {
                for first in &unused {
                    let mut whole = vec![first.clone()];
                    whole.extend(example.iter().cloned());
                    found.push(whole);
                }
            }
        }
        for shape in self.pieces(used, (i64::MIN, i64::MAX)) {
            // A number or text alone can't hide another missing part.
            let is_literal = matches!(shape, Shape::Numbers(..) | Shape::Text(_));
            if found.len() >= MAX_EXAMPLES || is_literal && rest.is_empty() {
                break;
            }
            let inside = self.types_in(ty, shape);
            let count = inside.len();
            let rows = fitting(&rows, shape, count);
            let types = inside.into_iter().chain(rest.iter().cloned()).collect();
            for mut example in self.missing_in(rows, types)? {
                let rest = example.split_off(count);
                let mut whole = vec![self.example(ty, shape, example)];
                whole.extend(rest);
                found.push(whole);
            }
        }
        found.truncate(MAX_EXAMPLES);
        self.depth -= 1;
        Ok(found)
    }

    fn is_useful_in(
        &mut self,
        rows: Vec<Row>,
        pattern: Row,
        types: Vec<Type>,
    ) -> Result<bool, TooComplicated> {
        self.step(&rows)?;
        let Some((ty, rest)) = types.split_first() else {
            return Ok(rows.is_empty());
        };
        self.depth += 1;
        let rows = without_alternatives(rows);
        for pattern in without_alternatives(vec![pattern]) {
            let takes_anything = takes_anything(pattern[0]);
            let (used, limits) = match shape_of(pattern[0]) {
                // Only numbers that fit the pattern matter.
                Some(Shape::Numbers(first, last)) => {
                    let mut used = shapes_in(&rows);
                    used.push(Shape::Numbers(first, last));
                    (used, (first, last))
                }
                Some(shape) => (vec![shape], (0, 0)),
                None if takes_anything => (shapes_in(&rows), (i64::MIN, i64::MAX)),
                // A range with nothing in it.
                None => continue,
            };
            if takes_anything && !self.unused(ty, &used).is_empty() {
                let others = rows.iter().filter(|row| self::takes_anything(row[0]));
                let others = others.map(|row| row[1..].to_vec()).collect();
                if self.is_useful_in(others, pattern[1..].to_vec(), rest.to_vec())? {
                    self.depth -= 1;
                    return Ok(true);
                }
            }
            for shape in self.pieces(used, limits) {
                let inside = self.types_in(ty, shape);
                let count = inside.len();
                let rows = fitting(&rows, shape, count);
                let Some(pattern) = fitting(std::slice::from_ref(&pattern), shape, count).pop()
                else {
                    continue;
                };
                let types = inside.into_iter().chain(rest.iter().cloned()).collect();
                if self.is_useful_in(rows, pattern, types)? {
                    self.depth -= 1;
                    return Ok(true);
                }
            }
        }
        self.depth -= 1;
        Ok(false)
    }

    /// Examples for the values that are in none of these shapes.
    fn unused(&self, ty: &Type, used: &[Shape]) -> Vec<Example> {
        if used.is_empty() {
            return vec![Example::Any];
        }
        let variants = |owner: Owner| {
            let names = self.globals.variant_names(owner).into_iter().enumerate();
            names
                .filter(|(index, _)| !used.contains(&Shape::Variant(*index)))
                .map(|(index, name)| {
                    let count = self.types_in(ty, Shape::Variant(index)).len();
                    Example::Variant(name.to_string(), vec![Example::Any; count])
                })
                .collect()
        };
        match ty {
            Type::Option(_) => variants(Owner::Option),
            Type::Result(..) => variants(Owner::Result),
            Type::Enum(id) => variants(Owner::Enum(*id)),
            Type::Bool => ([true, false].into_iter())
                .filter(|&value| !used.contains(&Shape::Bool(value)))
                .map(Example::Bool)
                .collect(),
            Type::Int => unused_number(used).into_iter().collect(),
            Type::String => {
                let mut text = "something else".to_string();
                while used.contains(&Shape::Text(&text)) {
                    text.push('!');
                }
                vec![Example::Literal(format!("{text:?}"))]
            }
            // A struct has only one shape.
            _ => Vec::new(),
        }
    }

    /// The shapes to look at one by one. Numbers are cut into pieces, so that
    /// each pattern fits a whole piece or nothing of it.
    fn pieces<'p>(&self, used: Vec<Shape<'p>>, limits: (i64, i64)) -> Vec<Shape<'p>> {
        let mut pieces: Vec<Shape> = Vec::new();
        let mut cuts = BTreeSet::new();
        let mut texts = BTreeSet::new();
        for shape in used {
            match shape {
                Shape::Numbers(first, last) => {
                    cuts.insert(i128::from(first));
                    cuts.insert(i128::from(last) + 1);
                }
                Shape::Text(text) => {
                    texts.insert(text);
                }
                _ if !pieces.contains(&shape) => pieces.push(shape),
                _ => {}
            }
        }
        pieces.extend(texts.into_iter().map(Shape::Text));
        let (low, high) = (i128::from(limits.0), i128::from(limits.1) + 1);
        let cuts: Vec<i128> = (cuts.into_iter())
            .filter(|cut| (low..=high).contains(cut))
            .collect();
        for pair in cuts.windows(2) {
            if let (Ok(first), Ok(last)) = (i64::try_from(pair[0]), i64::try_from(pair[1] - 1)) {
                pieces.push(Shape::Numbers(first, last));
            }
        }
        pieces
    }

    /// The types of the parts in a value of this shape.
    fn types_in(&self, ty: &Type, shape: Shape) -> Vec<Type> {
        match (ty, shape) {
            (Type::Option(value), Shape::Variant(0)) => vec![(**value).clone()],
            (Type::Result(value, _), Shape::Variant(0)) => vec![(**value).clone()],
            (Type::Result(_, error), Shape::Variant(1)) => vec![(**error).clone()],
            (Type::Enum(id), Shape::Variant(index)) => {
                self.globals.enums[id.0].variants[index].types.clone()
            }
            (Type::Struct(id), Shape::Struct) => {
                let fields = self.globals.structs[id.0].fields.iter();
                fields.map(|field| field.ty.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    fn example(&self, ty: &Type, shape: Shape, parts: Vec<Example>) -> Example {
        match (ty, shape) {
            (_, Shape::Bool(value)) => Example::Bool(value),
            (_, Shape::Numbers(first, last)) => {
                // The one closest to zero is the easiest to understand.
                Example::Literal(0.clamp(first, last).to_string())
            }
            (_, Shape::Text(text)) => Example::Literal(format!("{text:?}")),
            (Type::Struct(id), _) => {
                let item = &self.globals.structs[id.0];
                let names = item.fields.iter().map(|field| field.name.clone());
                Example::Struct(item.name.clone(), names.zip(parts).collect())
            }
            (_, Shape::Variant(index)) => {
                let owner = match ty {
                    Type::Option(_) => Owner::Option,
                    Type::Enum(id) => Owner::Enum(*id),
                    _ => Owner::Result,
                };
                let name = self.globals.variant_names(owner)[index];
                Example::Variant(name.to_string(), parts)
            }
            _ => Example::Any,
        }
    }
}

/// The number closest to zero that is in none of the ranges.
fn unused_number(used: &[Shape]) -> Option<Example> {
    let mut ranges: Vec<(i128, i128)> = (used.iter())
        .filter_map(|shape| match shape {
            Shape::Numbers(first, last) => Some((i128::from(*first), i128::from(*last))),
            _ => None,
        })
        .collect();
    ranges.sort_unstable();
    let mut best: Option<i128> = None;
    let mut gap = |first: i128, last: i128| {
        if first <= last {
            let number = 0.clamp(first, last);
            // Of 2 and -2, the positive one is nicer.
            if best.is_none_or(|best| (number.abs(), number < 0) < (best.abs(), best < 0)) {
                best = Some(number);
            }
        }
    };
    let mut next = i128::from(i64::MIN);
    for (first, last) in ranges {
        gap(next, first - 1);
        next = next.max(last + 1);
    }
    gap(next, i128::from(i64::MAX));
    best.map(|number| Example::Literal(number.to_string()))
}

/// Whether a pattern fits every value.
fn takes_anything(pattern: &Pattern) -> bool {
    matches!(pattern, Pattern::Any | Pattern::Name(_))
}

/// The shape that a pattern asks for. `None` if it takes anything, or nothing.
fn shape_of(pattern: &Pattern) -> Option<Shape<'_>> {
    Some(match pattern {
        Pattern::Int(value) => Shape::Numbers(*value, *value),
        Pattern::Range(first, last) if first <= last => Shape::Numbers(*first, *last),
        Pattern::String(text) => Shape::Text(text),
        Pattern::Bool(value) => Shape::Bool(*value),
        Pattern::Variant(index, _) => Shape::Variant(*index),
        Pattern::Struct(_) => Shape::Struct,
        Pattern::Any | Pattern::Name(_) | Pattern::Range(..) | Pattern::Or(_) => return None,
    })
}

fn shapes_in<'p>(rows: &[Row<'p>]) -> Vec<Shape<'p>> {
    let mut shapes: Vec<Shape> = Vec::new();
    for shape in rows.iter().filter_map(|row| shape_of(row[0])) {
        // Equal neighbours are common, and there can be many of them.
        if shapes.last() != Some(&shape) {
            shapes.push(shape);
        }
    }
    shapes
}

/// Turns a row that starts with `A | B` into one for `A` and one for `B`.
fn without_alternatives(rows: Vec<Row>) -> Vec<Row> {
    if !rows.iter().any(|row| matches!(row[0], Pattern::Or(_))) {
        return rows;
    }
    let mut simple = Vec::new();
    let mut todo: Vec<Row> = rows.into_iter().rev().collect();
    while let Some(row) = todo.pop() {
        match row[0] {
            Pattern::Or(patterns) => {
                for pattern in patterns.iter().rev() {
                    let mut new = row.clone();
                    new[0] = pattern;
                    todo.push(new);
                }
            }
            _ => simple.push(row),
        }
    }
    simple
}

/// The rows that fit a shape, with the parts of the value in place of it.
fn fitting<'p>(rows: &[Row<'p>], shape: Shape, count: usize) -> Vec<Row<'p>> {
    const ANY: &Pattern = &Pattern::Any;
    (rows.iter())
        .filter_map(|row| {
            let mut parts: Row = match (row[0], shape) {
                (pattern, _) if takes_anything(pattern) => vec![ANY; count],
                (Pattern::Variant(index, parts), Shape::Variant(wanted)) if *index == wanted => {
                    parts.iter().collect()
                }
                (Pattern::Struct(fields), Shape::Struct) => {
                    let mut parts = vec![ANY; count];
                    for (index, pattern) in fields {
                        parts[*index] = pattern;
                    }
                    parts
                }
                (pattern, Shape::Numbers(first, last)) => match shape_of(pattern) {
                    Some(Shape::Numbers(from, to)) if from <= first && last <= to => Vec::new(),
                    _ => return None,
                },
                (pattern, _) if shape_of(pattern) == Some(shape) => Vec::new(),
                _ => return None,
            };
            parts.extend(&row[1..]);
            Some(parts)
        })
        .collect()
}
