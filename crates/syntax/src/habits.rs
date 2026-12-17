//! Joins repeated mistakes.
//!
//! A habit from another language, such as semicolons, shows up many times in
//! one file. That is one mistake, so it gives one error: it is about the first
//! place, the others are attached as labels, and the fix covers all of them.

use std::collections::HashMap;

use nawia_diagnostics::Diagnostic;

/// A diagnostic, and for a habit the text that makes two of them the same one.
#[derive(Debug)]
pub(crate) struct Found {
    pub diagnostic: Diagnostic,
    pub habit: Option<String>,
}

/// Puts the diagnostics in the order of the file and joins the habits.
pub(crate) fn join(mut found: Vec<Found>) -> Vec<Diagnostic> {
    found.sort_by_key(|f| f.diagnostic.main.span.start);
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    // For each habit, the index of its diagnostic and how often it came back.
    let mut habits: HashMap<(&str, String), (usize, usize)> = HashMap::new();
    for Found { diagnostic, habit } in found {
        if let Some(habit) = habit {
            let key = (diagnostic.code, habit);
            if let Some((first, repeats)) = habits.get_mut(&key) {
                *repeats += 1;
                let first = &mut diagnostics[*first];
                first.others.push(diagnostic.main);
                first.others.extend(diagnostic.others);
                let edits = diagnostic.help.into_iter().flat_map(|help| help.edits);
                if let Some(help) = first.help.first_mut() {
                    help.edits.extend(edits);
                }
                continue;
            }
            habits.insert(key, (diagnostics.len(), 0));
        }
        diagnostics.push(diagnostic);
    }
    for (index, repeats) in habits.into_values() {
        let note = match repeats {
            0 => continue,
            1 => "There is 1 more like this in the file.".to_string(),
            _ => format!("There are {repeats} more like this in the file."),
        };
        let explanation = &mut diagnostics[index].explanation;
        *explanation = Some(match explanation.take() {
            Some(text) => format!("{text}\n{note}"),
            None => note,
        });
    }
    diagnostics
}
