use crate::Span;

/// How bad it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// The program can't run.
    Error,
    /// The program can run, but something looks wrong.
    Warning,
    /// The program was running, and had to stop.
    Panic,
}

/// One message to the programmer. It holds data only, so the terminal, the
/// playground and the editor can each show it in their own way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Error or warning.
    pub severity: Severity,
    /// The stable code, such as `E0001`. Empty for a panic.
    pub code: &'static str,
    /// What is wrong, in one line.
    pub title: String,
    /// The exact spot that is wrong.
    pub main: Label,
    /// Other spots that help to explain it. If the same mistake was made many
    /// times, these are all the other places, in the order of the file. There
    /// can be thousands, so the terminal shows only the first few.
    pub others: Vec<Label>,
    /// Lines that are shown without any marks, because they give context.
    pub context: Vec<Span>,
    /// More words, for when the title isn't enough. A newline starts a new
    /// paragraph. Long lines are wrapped when shown.
    pub explanation: Option<String>,
    /// Whether the explanation is text of the running program, as in
    /// `panic("...")`. Then its lines are shown as they are, and not wrapped.
    pub as_written: bool,
    /// Ways to fix it.
    pub help: Vec<Help>,
}

/// A span with a few words about it. The text may be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// The code this is about.
    pub span: Span,
    /// What to say about it.
    pub text: String,
}

/// A way to fix the problem, in words and, when we know it, as exact edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Help {
    /// The advice.
    pub message: String,
    /// Changes that together make the fix. They don't overlap.
    pub edits: Vec<Edit>,
}

/// Replaces one piece of the source. An empty span inserts, and an empty
/// replacement deletes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// What to replace.
    pub span: Span,
    /// What to put there.
    pub replacement: String,
}

impl Edit {
    /// Replaces `span` with `replacement`.
    pub fn new(span: Span, replacement: impl Into<String>) -> Self {
        Edit {
            span,
            replacement: replacement.into(),
        }
    }
}

impl Diagnostic {
    /// An error about `span`. `label` is shown right next to the code.
    pub fn error(
        code: &'static str,
        title: impl Into<String>,
        span: Span,
        label: impl Into<String>,
    ) -> Self {
        Diagnostic {
            severity: Severity::Error,
            code,
            title: title.into(),
            main: Label {
                span,
                text: label.into(),
            },
            others: Vec::new(),
            context: Vec::new(),
            explanation: None,
            as_written: false,
            help: Vec::new(),
        }
    }

    /// A warning about `span`.
    pub fn warning(
        code: &'static str,
        title: impl Into<String>,
        span: Span,
        label: impl Into<String>,
    ) -> Self {
        Diagnostic {
            severity: Severity::Warning,
            ..Diagnostic::error(code, title, span, label)
        }
    }

    /// A running program had to stop at `span`.
    pub fn panic(title: impl Into<String>, span: Span, label: impl Into<String>) -> Self {
        Diagnostic {
            severity: Severity::Panic,
            ..Diagnostic::error("", title, span, label)
        }
    }

    /// Points at another spot that helps to explain the problem.
    pub fn with_label(mut self, span: Span, text: impl Into<String>) -> Self {
        self.others.push(Label {
            span,
            text: text.into(),
        });
        self
    }

    /// Also shows the lines of `span`, without marking them.
    pub fn with_context(mut self, span: Span) -> Self {
        self.context.push(span);
        self
    }

    /// Explains the problem in more words.
    pub fn with_explanation(mut self, text: impl Into<String>) -> Self {
        self.explanation = Some(text.into());
        self
    }

    /// Adds more words that come from the running program. Their lines stay
    /// as the program wrote them.
    pub fn with_text_of_program(mut self, text: impl Into<String>) -> Self {
        self.explanation = Some(text.into());
        self.as_written = true;
        self
    }

    /// Adds advice without an exact fix.
    pub fn with_help(self, message: impl Into<String>) -> Self {
        self.with_fix(message, Vec::new())
    }

    /// Adds advice with the edits that carry it out.
    pub fn with_fix(mut self, message: impl Into<String>, edits: Vec<Edit>) -> Self {
        self.help.push(Help {
            message: message.into(),
            edits,
        });
        self
    }
}
