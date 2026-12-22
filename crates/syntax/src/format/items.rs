//! Declarations, types and blocks.

use crate::ast::*;

use super::doc::{Doc, Line, print};
use super::rows::{Brackets, Note, list, stack};
use super::{Formatter, concat};

impl Formatter<'_> {
    /// The declarations of a file. Each one is laid out by itself, because
    /// how many lines it takes decides what stands around it.
    pub(super) fn program(&mut self, program: &Program) -> Vec<Line> {
        let items = &program.items;
        let rows = self.rows(0, self.source.len(), items, |item| item.span, Self::item);
        let mut lines: Vec<Line> = Vec::new();
        let mut before_is_long = false;
        let note = |lines: &mut Vec<Line>, note: Note| {
            if note.blank && !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.push(Line {
                code: note.text,
                comment: None,
            });
        };
        for row in rows.rows {
            let mut code = print(&row.doc);
            if let Some(last) = code.last_mut() {
                last.comment = row.trailing;
            }
            // Declarations of one line may stand together, if the writer put
            // them so. Longer ones get an empty line around them.
            let is_long = code.len() > 1;
            let apart = !lines.is_empty() && (is_long || before_is_long);
            let mut leading = row.leading.into_iter();
            match leading.next() {
                Some(first) => {
                    let blank = first.blank || apart;
                    note(&mut lines, Note { blank, ..first });
                    leading.for_each(|next| note(&mut lines, next));
                    if row.blank {
                        lines.push(Line::default());
                    }
                }
                None if (row.blank || apart) && !lines.is_empty() => lines.push(Line::default()),
                None => {}
            }
            lines.extend(code);
            before_is_long = is_long;
        }
        for dangling in rows.dangling {
            note(&mut lines, dangling);
        }
        lines
    }

    fn item(&mut self, item: &Item) -> Doc {
        match &item.kind {
            ItemKind::Function(function) => self.function(function),
            ItemKind::Struct(declaration) => {
                let open = self.token_at(declaration.name.span.end);
                let fields = self.fields(open, &declaration.fields);
                let brackets = self.braces(open, None);
                let name = &declaration.name.text;
                concat([Doc::text(format!("struct {name} ")), list(brackets, fields)])
            }
            ItemKind::Enum(declaration) => {
                let open = self.token_at(declaration.name.span.end);
                let (start, end) = self.inside(open);
                let variants = &declaration.variants;
                let rows = self.rows(start, end, variants, |v| v.span, Self::variant);
                let brackets = self.braces(open, None);
                let name = &declaration.name.text;
                concat([Doc::text(format!("enum {name} ")), list(brackets, rows)])
            }
            ItemKind::Constant(constant) => {
                let ty = constant.ty.as_ref().map(|ty| self.ty(ty));
                let start = declaration_start("let", &constant.name.text, ty.as_deref());
                concat([Doc::text(start), self.expr(&constant.value)])
            }
        }
    }

    fn function(&mut self, function: &Function) -> Doc {
        let open = self.token_at(function.name.span.end);
        let params = self.fields(open, &function.params);
        let brackets = self.parentheses(open);
        let result = match &function.result {
            Some(ty) => format!(" -> {} ", self.ty(ty)),
            None => " ".to_string(),
        };
        concat([
            Doc::text(format!("fn {}", function.name.text)),
            list(brackets, params),
            Doc::text(result),
            self.block(&function.body, Shape::Free),
        ])
    }

    /// `name: Type` rows, between the brackets that `open` starts.
    fn fields(&mut self, open: usize, fields: &[Field]) -> super::rows::Rows {
        let (start, end) = self.inside(open);
        let span = |field: &Field| field.name.span.to(field.ty.span);
        self.rows(start, end, fields, span, |f, field| {
            Doc::text(format!("{}: {}", field.name.text, f.ty(&field.ty)))
        })
    }

    fn variant(&mut self, variant: &Variant) -> Doc {
        if variant.types.is_empty() {
            return Doc::text(&variant.name.text);
        }
        let open = self.token_at(variant.name.span.end);
        let (start, end) = self.inside(open);
        let rows = self.rows(
            start,
            end,
            &variant.types,
            |ty| ty.span,
            |f, ty| Doc::text(f.ty(ty)),
        );
        concat([
            Doc::text(&variant.name.text),
            list(self.parentheses(open), rows),
        ])
    }

    /// The offsets just inside of the brackets that the token `open` starts.
    pub(super) fn inside(&self, open: usize) -> (usize, usize) {
        let start = (self.tokens.get(open)).map_or(self.source.len(), |token| token.span.end);
        (start, self.start_of(self.closer(open)).max(start))
    }

    pub(super) fn parentheses(&self, open: usize) -> Brackets {
        Brackets {
            open: "(",
            close: ")",
            spaced: false,
            broken: self.breaks_after(open),
            tail: None,
        }
    }

    pub(super) fn braces(&self, open: usize, tail: Option<&'static str>) -> Brackets {
        Brackets {
            open: "{",
            close: "}",
            spaced: true,
            broken: self.breaks_after(open),
            tail,
        }
    }

    /// A type is always on one line.
    pub(super) fn ty(&self, ty: &Type) -> String {
        let join = |types: &[Type]| -> String {
            let types: Vec<String> = types.iter().map(|ty| self.ty(ty)).collect();
            types.join(", ")
        };
        match &ty.kind {
            TypeKind::Named { name, args } if args.is_empty() => name.text.clone(),
            TypeKind::Named { name, args } => format!("{}<{}>", name.text, join(args)),
            TypeKind::Function { params, result } => match result {
                Some(result) => format!("fn({}) -> {}", join(params), self.ty(result)),
                None => format!("fn({})", join(params)),
            },
            TypeKind::Error => self.slice(ty.span).to_string(),
        }
    }

    /// A block. Its statements stand below each other.
    pub(super) fn block(&mut self, block: &Block, shape: Shape) -> Doc {
        let (inside, is_short) = self.block_inside(block);
        let Some(inside) = inside else {
            return Doc::text("{}");
        };
        let lines = concat([
            Doc::text("{"),
            Doc::indent(concat([Doc::Line, inside])),
            Doc::Line,
            Doc::text("}"),
        ]);
        match shape {
            // The group around all the blocks of an `if` decides.
            Shape::Shared => lines,
            Shape::Free => Doc::whole_group_if(lines, !is_short),
            Shape::Open => Doc::group_if(lines, true),
        }
    }

    /// What stands between the braces of a block, if anything. Also says
    /// whether the block may be on one line: it was written on one, and has
    /// no more than one statement.
    fn block_inside(&mut self, block: &Block) -> (Option<Doc>, bool) {
        let (start, end) = (block.span.start + 1, block.span.end.saturating_sub(1));
        let parts: Vec<Part> = (block.statements.iter().map(Part::Statement))
            .chain(block.value.iter().map(|value| Part::Value(value)))
            .collect();
        let span = |part: &Part| match part {
            Part::Statement(statement) => statement.span,
            Part::Value(value) => value.span,
        };
        let rows = self.rows(start, end.max(start), &parts, span, |f, part| match part {
            Part::Statement(statement) => f.statement(statement),
            Part::Value(value) => f.expr(value),
        });
        if rows.is_empty() {
            return (None, true);
        }
        let is_short = parts.len() == 1 && !self.has_line_break(block.span);
        (Some(stack(rows, "")), is_short)
    }

    /// Whether a block was written on one line and can stay there.
    pub(super) fn is_on_one_line(&self, block: &Block) -> bool {
        block.statements.len() + block.value.iter().len() <= 1 && !self.has_line_break(block.span)
    }
}

/// A statement of a block, or the value at its end.
enum Part<'a> {
    Statement(&'a Stmt),
    Value(&'a Expr),
}

/// How a block decides whether it is on one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// By itself: on one line if it was written so and fits.
    Free,
    /// Together with the other blocks of its `if`.
    Shared,
    /// Never.
    Open,
}

/// `let name: Type = `
pub(super) fn declaration_start(keyword: &str, name: &str, ty: Option<&str>) -> String {
    match ty {
        Some(ty) => format!("{keyword} {name}: {ty} = "),
        None => format!("{keyword} {name} = "),
    }
}
