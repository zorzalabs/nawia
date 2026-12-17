//! Collects the messages, and joins those that are about the same mistake.

use std::collections::HashMap;

use nawia_diagnostics::{Diagnostic, Severity};

#[derive(Debug, Clone, Default)]
pub(crate) struct Reports {
    pub list: Vec<Diagnostic>,
    /// How many errors were found, also counting those that were joined.
    pub count: usize,
    /// For each mistake that can show up in many places, its message.
    joined: HashMap<(&'static str, String), usize>,
}

impl Reports {
    pub fn add(&mut self, diagnostic: Diagnostic) {
        self.count += usize::from(diagnostic.severity == Severity::Error);
        self.list.push(diagnostic);
    }

    /// Adds a message about a mistake that can show up in many places, such as
    /// a misspelled name. `mistake` says which one it is. Only the first place
    /// gets a message, and the others are attached to it.
    pub fn join(&mut self, mistake: impl Into<String>, diagnostic: Diagnostic) {
        let key = (diagnostic.code, mistake.into());
        let Some(&first) = self.joined.get(&key) else {
            self.joined.insert(key, self.list.len());
            return self.add(diagnostic);
        };
        self.count += usize::from(diagnostic.severity == Severity::Error);
        let first = &mut self.list[first];
        if first.main.span == diagnostic.main.span {
            return;
        }
        first.others.push(diagnostic.main);
        let edits = diagnostic.help.into_iter().flat_map(|help| help.edits);
        if let Some(help) = first.help.first_mut()
            && !help.edits.is_empty()
        {
            for edit in edits {
                if !help.edits.contains(&edit) {
                    help.edits.push(edit);
                }
            }
        }
    }
}
