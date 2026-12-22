//! Source files, spans, diagnostics, and the renderer that turns them into
//! error messages that teach.

mod diagnostic;
mod render;
mod similar;
mod source;
mod span;

pub use diagnostic::{Diagnostic, Edit, Help, Label, Severity};
pub use render::{Color, render, render_narrow};
pub use similar::similar;
pub use source::{Position, SourceFile};
pub use span::Span;
