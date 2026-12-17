//! The typed tree: what the checker makes out of a correct program.
//!
//! Every name is resolved and every expression has its type, so a backend never
//! has to look anything up or guess.

use nawia_diagnostics::Span;

use crate::Type;

/// A struct declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Struct {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// Its fields, in the order of the declaration.
    pub fields: Vec<Field>,
}

/// A field of a struct.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// Its type.
    pub ty: Type,
}

/// An enum declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct Enum {
    /// What it is called.
    pub name: String,
    /// Where its name is.
    pub span: Span,
    /// Its variants, in the order of the declaration.
    pub variants: Vec<Variant>,
}

/// A variant of an enum.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    /// What it is called.
    pub name: String,
    /// Where it is declared, with its types.
    pub span: Span,
    /// The types of the values in it.
    pub types: Vec<Type>,
}
