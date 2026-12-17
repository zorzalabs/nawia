//! `nawia repl`: reads code, runs it, shows its value, and waits for more.

use std::io::{self, BufRead, IsTerminal};
use std::process::ExitCode;

use nawia_diagnostics::{Diagnostic, SourceFile};
use nawia_interp::{Ending, Interactive, Reply};
use nawia_types::{Added, Session};

use crate::output::Output;
use crate::{color, fail, messages};

const WELCOME: &str = "Nawia. Where your bugs go to die. `:help` shows what you can do here.\n";

const HELP: &str = "\
Type code to run it. An expression shows its value and its type:

  > [1, 2, 3].map(fn(x) { x * 2 })
  [2, 4, 6] : Array<Int>

Everything that you declare stays, and can be declared again. Functions can use
a `let`, but not a `var`. If something is not complete, the next line belongs to
it. Two empty lines end it in any case.

  :type CODE  Show the type of an expression, without running it
  :help       Show this help
  :quit       Leave. Ctrl+D does the same
";

/// How an error names the place of the code.
const NAME: &str = "repl";

struct Repl {
    session: Session,
    values: Interactive,
    output: Output,
}

pub fn repl() -> ExitCode {
    let mut repl = Repl {
        session: Session::default(),
        values: Interactive::default(),
        output: Output::new(),
    };
    // Prompts are for people, not for input from a file.
    let is_typed = io::stdin().is_terminal() && repl.output.is_watched();
    if is_typed {
        repl.output.write(WELCOME);
    }
    let mut stdin = io::stdin().lock();
    // The lines of an input that isn't complete yet.
    let mut waiting = String::new();
    loop {
        if is_typed {
            repl.output
                .write(if waiting.is_empty() { "> " } else { "| " });
        }
        let mut line = Vec::new();
        match stdin.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) => return fail(&format!("can't read the input: {error}")),
        }
        let Ok(line) = String::from_utf8(line) else {
            repl.output.write("error: this line is not UTF-8 text\n");
            continue;
        };
        if waiting.is_empty() {
            match line.trim() {
                "" => continue,
                ":quit" | ":q" => return repl.leave(false),
                command if command.starts_with(':') => {
                    repl.command(command);
                    continue;
                }
                _ => {}
            }
        }
        let is_given_up = line.trim().is_empty() && waiting.ends_with("\n\n");
        waiting.push_str(&line);
        if is_given_up || !nawia_syntax::needs_more(&waiting) {
            repl.input(&std::mem::take(&mut waiting));
        }
        if repl.output.is_broken() {
            break;
        }
    }
    // The last input can end without being complete.
    if !waiting.is_empty() {
        repl.input(&waiting);
    }
    repl.leave(is_typed)
}

impl Repl {
    fn leave(mut self, needs_newline: bool) -> ExitCode {
        if needs_newline {
            // After Ctrl+D, the cursor still stands behind the prompt.
            self.output.write("\n");
        }
        self.output.finish().unwrap_or(ExitCode::SUCCESS)
    }

    fn command(&mut self, command: &str) {
        let (name, rest) = command.split_once(' ').unwrap_or((command, ""));
        match name {
            ":help" | ":h" => self.output.write(HELP),
            ":type" | ":t" => self.show_type(rest.trim()),
            _ => self.output.write(&format!(
                "error: there is no command `{name}`\n\nhelp: `:help` shows all commands\n\n"
            )),
        }
    }

    fn show_type(&mut self, code: &str) {
        let added = self.session.add(code);
        self.show_messages(&added);
        let value_type = match added.code {
            Some(code) => code.value_type,
            None => return,
        };
        self.output.write(&match value_type {
            Some(value_type) => format!("{value_type}\n"),
            None => "error: there is no value\n\nhelp: write an expression, as in \
                     `:type 1 + 2`\n"
                .to_string(),
        });
    }

    /// Checks and runs an input.
    fn input(&mut self, input: &str) {
        let added = self.session.add(input);
        let meant = match input.trim() {
            "help" => Some(":help"),
            "quit" | "exit" => Some(":quit"),
            _ => None,
        };
        if let (Some(meant), None) = (meant, &added.code) {
            let help = format!("help: you can write `{meant}`\n");
            return self.output.write(&help);
        }
        self.show_messages(&added);
        let Some(code) = &added.code else {
            return;
        };
        let program = added.session.program();
        let reply = self.values.run(program, code, &mut self.output);
        match reply {
            Reply::Done(value) => {
                if let Some(value) = value {
                    let value_type = code.value_type.as_deref().unwrap_or("_");
                    self.output.write(&format!("{value} : {value_type}\n"));
                }
                for note in &added.notes {
                    self.output.write(&format!("note: {note}\n"));
                }
                self.session = added.session;
            }
            // The rest of the input didn't run, so its names have no values.
            // The old session goes on.
            Reply::Returned(value) => self.output.write(&format!("{value}\n")),
            Reply::Stopped(Ending::Panic(panic)) => self.show_all(&added.session, &[*panic]),
            Reply::Stopped(_) => {}
        }
    }

    fn show_messages(&mut self, added: &Added) {
        if !added.diagnostics.is_empty() {
            self.show_all(&added.session, &added.diagnostics);
        }
    }

    /// Messages go where everything else goes, so that all stays in order.
    fn show_all(&mut self, session: &Session, diagnostics: &[Diagnostic]) {
        let file = SourceFile::new(NAME, session.source());
        let color = color(self.output.is_watched());
        self.output.write(&messages(&file, diagnostics, color));
        self.output.write("\n");
    }
}
