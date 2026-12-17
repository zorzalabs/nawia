//! Shows a syntax tree as text, for tests and for `nawia debug ast`.
//!
//! Each node is a list in parentheses, so `a + b * c` becomes
//! `(+ a (* b c))`. A node that doesn't fit on a line is split over several.

use nawia_diagnostics::Span;

use crate::ast::*;

/// The longest line, if there is a choice.
const WIDTH: usize = 80;

/// Shows the tree as text that ends with a newline.
pub fn dump(program: &Program) -> String {
    let mut out = String::new();
    for item in &program.items {
        item_node(item).write(0, &mut out);
        out.push('\n');
    }
    out
}

/// What all nodes have in common, so that code which doesn't care about their
/// kind can walk through them.
#[derive(Debug)]
pub(crate) struct Node {
    pub label: String,
    /// Only the tests look at it.
    #[cfg_attr(not(test), expect(dead_code))]
    pub span: Span,
    pub children: Vec<Node>,
}

impl Node {
    fn new(label: impl Into<String>, span: Span, children: Vec<Node>) -> Self {
        Node {
            label: label.into(),
            span,
            children,
        }
    }

    fn leaf(label: impl Into<String>, span: Span) -> Self {
        Node::new(label, span, Vec::new())
    }

    /// The node on one line, unless it gets longer than `limit`.
    pub(crate) fn on_one_line(&self, limit: usize) -> Option<String> {
        if self.children.is_empty() {
            return (self.label.len() <= limit).then(|| self.label.clone());
        }
        let mut line = format!("({}", self.label);
        for child in &self.children {
            let left = limit.checked_sub(line.len() + 2)?;
            line.push(' ');
            line.push_str(&child.on_one_line(left)?);
        }
        line.push(')');
        Some(line)
    }

    fn write(&self, indent: usize, out: &mut String) {
        out.push_str(&" ".repeat(indent));
        if self.children.is_empty() {
            return out.push_str(&self.label);
        }
        if let Some(line) = self.on_one_line(WIDTH.saturating_sub(indent)) {
            return out.push_str(&line);
        }
        out.push('(');
        out.push_str(&self.label);
        // Names stay on the first line: `(fn area` says more than `(fn`.
        let names = (self.children.iter())
            .take_while(|child| child.children.is_empty())
            .count();
        let (names, rest) = self.children.split_at(names);
        for name in names {
            out.push(' ');
            out.push_str(&name.label);
        }
        for child in rest {
            out.push('\n');
            child.write(indent + 2, out);
        }
        out.push(')');
    }
}

pub(crate) fn item_node(item: &Item) -> Node {
    let (label, children) = match &item.kind {
        ItemKind::Function(f) => {
            let mut children = vec![name_node(&f.name)];
            children.extend(
                f.params
                    .iter()
                    .map(|p| typed("param", &p.name, Some(&p.ty))),
            );
            children.extend(f.result.iter().map(result_node));
            children.push(block_node(&f.body));
            ("fn", children)
        }
        ItemKind::Struct(s) => {
            let mut children = vec![name_node(&s.name)];
            children.extend(
                s.fields
                    .iter()
                    .map(|f| typed("field", &f.name, Some(&f.ty))),
            );
            ("struct", children)
        }
        ItemKind::Enum(e) => {
            let mut children = vec![name_node(&e.name)];
            children.extend(e.variants.iter().map(|v| {
                let mut children = vec![name_node(&v.name)];
                children.extend(v.types.iter().map(type_node));
                Node::new("variant", v.span, children)
            }));
            ("enum", children)
        }
        ItemKind::Constant(c) => {
            let mut children = vec![name_node(&c.name)];
            children.extend(c.ty.iter().map(type_node));
            children.push(expr_node(&c.value));
            ("const", children)
        }
    };
    Node::new(label, item.span, children)
}

fn name_node(name: &Name) -> Node {
    match name.is_missing() {
        true => Node::leaf("<missing>", name.span),
        false => Node::leaf(&name.text, name.span),
    }
}

fn binding_node(binding: &Binding) -> Node {
    match binding {
        Binding::Name(name) => name_node(name),
        Binding::Ignore(span) => Node::leaf("_", *span),
    }
}

fn typed(label: &str, name: &Name, ty: Option<&Type>) -> Node {
    let Some(ty) = ty else {
        return name_node(name);
    };
    Node::new(
        label,
        name.span.to(ty.span),
        vec![name_node(name), type_node(ty)],
    )
}

fn result_node(ty: &Type) -> Node {
    Node::new("->", ty.span, vec![type_node(ty)])
}

fn type_node(ty: &Type) -> Node {
    match &ty.kind {
        TypeKind::Named { name, args } => Node::new(
            if name.is_missing() {
                "<missing>"
            } else {
                &name.text
            },
            ty.span,
            args.iter().map(type_node).collect(),
        ),
        TypeKind::Function { params, result } => {
            let mut children: Vec<Node> = params.iter().map(type_node).collect();
            children.extend(result.iter().map(|ty| result_node(ty)));
            // Without anything in it, it would look like a name.
            let label = if children.is_empty() { "(fn)" } else { "fn" };
            Node::new(label, ty.span, children)
        }
        TypeKind::Error => Node::leaf("<error>", ty.span),
    }
}

fn block_node(block: &Block) -> Node {
    let mut children: Vec<Node> = block.statements.iter().map(stmt_node).collect();
    if let Some(value) = &block.value {
        children.push(expr_node(value));
    } else if !children.is_empty() {
        // Tells `{ a }` from a block that ends with a statement.
        children.push(Node::leaf("()", Span::at(block.span.end)));
    }
    let label = if children.is_empty() { "{}" } else { "block" };
    Node::new(label, block.span, children)
}

fn stmt_node(stmt: &Stmt) -> Node {
    let (label, children) = match &stmt.kind {
        StmtKind::Let {
            mutable,
            name,
            ty,
            value,
        } => {
            let mut children = vec![binding_node(name)];
            children.extend(ty.iter().map(type_node));
            children.push(expr_node(value));
            (if *mutable { "var" } else { "let" }.to_string(), children)
        }
        StmtKind::Assign { target, op, value } => {
            let op = op.map_or("", BinaryOp::symbol);
            (format!("{op}="), vec![expr_node(target), expr_node(value)])
        }
        StmtKind::While { condition, body } => (
            "while".to_string(),
            vec![expr_node(condition), block_node(body)],
        ),
        StmtKind::For {
            names,
            iterable,
            body,
        } => {
            let mut children = match names {
                ForNames::One(name) => vec![binding_node(name)],
                ForNames::Entry(key, value) => vec![Node::new(
                    "entry",
                    key.span().to(value.span()),
                    vec![binding_node(key), binding_node(value)],
                )],
            };
            children.push(match iterable {
                Iterable::Range {
                    start,
                    end,
                    inclusive,
                } => Node::new(
                    if *inclusive { "..=" } else { ".." },
                    start.span.to(end.span),
                    vec![expr_node(start), expr_node(end)],
                ),
                Iterable::Value(value) => expr_node(value),
            });
            children.push(block_node(body));
            ("for".to_string(), children)
        }
        // A statement of its own, whose value is lost.
        StmtKind::Expr(value) => ("drop".to_string(), vec![expr_node(value)]),
        StmtKind::Error => ("<error>".to_string(), Vec::new()),
    };
    Node::new(label, stmt.span, children)
}

fn expr_node(expr: &Expr) -> Node {
    let mut children = Vec::new();
    let label = match &expr.kind {
        ExprKind::Int(value) => value.to_string(),
        ExprKind::Float(value) => format!("{value:?}"),
        ExprKind::Bool(value) => value.to_string(),
        ExprKind::Unit => "()".to_string(),
        ExprKind::Name(name) => name.clone(),
        ExprKind::String(parts) => match &parts[..] {
            [] => "\"\"".to_string(),
            [StringPart::Text(text)] => format!("{text:?}"),
            parts => {
                children.extend(parts.iter().map(|part| match part {
                    StringPart::Text(text) => Node::leaf(format!("{text:?}"), expr.span),
                    StringPart::Code(code) => expr_node(code),
                }));
                "string".to_string()
            }
        },
        ExprKind::Variant { enum_name, name } => match enum_name {
            Some(enum_name) => format!("{}.{}", enum_name.text, name.text),
            None => name.text.clone(),
        },
        ExprKind::Struct { name, fields } => {
            children.push(name_node(name));
            children.extend(fields.iter().map(|(name, value)| {
                let span = name.span.to(value.span);
                Node::new("field", span, vec![name_node(name), expr_node(value)])
            }));
            "struct".to_string()
        }
        ExprKind::Array(items) => {
            children.extend(items.iter().map(expr_node));
            if items.is_empty() { "[]" } else { "array" }.to_string()
        }
        ExprKind::Map(entries) => {
            children.extend(entries.iter().map(|(key, value)| {
                let span = key.span.to(value.span);
                Node::new(":", span, vec![expr_node(key), expr_node(value)])
            }));
            if entries.is_empty() { "[:]" } else { "map" }.to_string()
        }
        ExprKind::Paren(inner) => {
            children.push(expr_node(inner));
            "paren".to_string()
        }
        ExprKind::Unary { op, operand } => {
            children.push(expr_node(operand));
            op.symbol().to_string()
        }
        ExprKind::Binary {
            op, left, right, ..
        } => {
            children.extend([expr_node(left), expr_node(right)]);
            op.symbol().to_string()
        }
        ExprKind::Call { callee, args } => {
            children.push(expr_node(callee));
            children.extend(args.iter().map(expr_node));
            "call".to_string()
        }
        ExprKind::Index { base, index } => {
            children.extend([expr_node(base), expr_node(index)]);
            "index".to_string()
        }
        ExprKind::Field { base, name } => {
            children.extend([expr_node(base), name_node(name)]);
            ".".to_string()
        }
        ExprKind::Try(inner) => {
            children.push(expr_node(inner));
            "?".to_string()
        }
        ExprKind::Block(block) => return block_node(block),
        ExprKind::If {
            condition,
            then,
            otherwise,
        } => {
            children.extend([expr_node(condition), block_node(then)]);
            children.extend(otherwise.iter().map(|o| expr_node(o)));
            "if".to_string()
        }
        ExprKind::Match { subject, arms } => {
            children.push(expr_node(subject));
            children.extend(arms.iter().map(arm_node));
            "match".to_string()
        }
        ExprKind::Closure {
            params,
            result,
            body,
        } => {
            let params = params.iter();
            children.extend(params.map(|(name, ty)| typed("param", name, ty.as_ref())));
            children.extend(result.iter().map(result_node));
            children.push(block_node(body));
            "closure".to_string()
        }
        ExprKind::Return(value) => {
            children.extend(value.iter().map(|value| expr_node(value)));
            "return".to_string()
        }
        ExprKind::Break => "break".to_string(),
        ExprKind::Continue => "continue".to_string(),
        ExprKind::Error(parts) => {
            children.extend(parts.iter().map(expr_node));
            "<error>".to_string()
        }
    };
    Node::new(label, expr.span, children)
}

fn arm_node(arm: &Arm) -> Node {
    let mut children = vec![pattern_node(&arm.pattern)];
    if let Some(guard) = &arm.guard {
        children.push(Node::new("if", guard.span, vec![expr_node(guard)]));
    }
    children.push(expr_node(&arm.body));
    Node::new("arm", arm.span, children)
}

fn pattern_node(pattern: &Pattern) -> Node {
    let mut children = Vec::new();
    let label = match &pattern.kind {
        PatternKind::Wildcard => "_".to_string(),
        PatternKind::Name(name) => name.clone(),
        PatternKind::Int(value) => value.to_string(),
        PatternKind::String(text) => format!("{text:?}"),
        PatternKind::Bool(value) => value.to_string(),
        PatternKind::Range {
            start,
            end,
            inclusive,
        } => match inclusive {
            true => format!("{start}..={end}"),
            false => format!("{start}..{end}"),
        },
        PatternKind::Variant {
            enum_name,
            name,
            args,
        } => {
            children.extend(args.iter().map(pattern_node));
            match enum_name {
                Some(enum_name) => format!("{}.{}", enum_name.text, name.text),
                None => name.text.clone(),
            }
        }
        PatternKind::Struct { name, fields, rest } => {
            children.push(name_node(name));
            children.extend(fields.iter().map(|(name, pattern)| match pattern {
                Some(pattern) => Node::new(
                    "field",
                    name.span.to(pattern.span),
                    vec![name_node(name), pattern_node(pattern)],
                ),
                None => name_node(name),
            }));
            if *rest {
                children.push(Node::leaf("..", Span::at(pattern.span.end)));
            }
            "struct".to_string()
        }
        PatternKind::Or(patterns) => {
            children.extend(patterns.iter().map(pattern_node));
            "|".to_string()
        }
        PatternKind::Error => "<error>".to_string(),
    };
    Node::new(label, pattern.span, children)
}
