//! The layout engine of the formatter.
//!
//! The formatter doesn't write text directly. It first describes the code as
//! a [`Doc`]: pieces of text, and places where a line *may* end. Then
//! [`print`] decides which of those places really become line ends, so that
//! every line fits into [`WIDTH`] columns where that is possible.
//!
//! The unit of that decision is the group. A group is printed on one line if
//! it fits. If not, *all* of its own breaks become new lines, and the groups
//! inside of it get the same choice again, each for itself. So a long call is
//! first split into one argument per line, and only an argument that is still
//! too long is split further.
//!
//! This is the method of Philip Wadler's "A prettier printer", in the form
//! that the JavaScript formatter Prettier made popular.

/// The longest line, where there is a choice.
pub(crate) const WIDTH: usize = 80;

/// How far the inside of a block or a list moves to the right.
const INDENT: usize = 2;

/// A description of code that leaves open where its lines end.
#[derive(Debug, Clone)]
pub(crate) enum Doc {
    /// Text without a line break in it.
    Text(String),
    /// A space, or a new line if the group around it is broken.
    Line,
    /// Nothing, or a new line if the group around it is broken.
    Soft,
    /// Always a new line. It breaks every group around it.
    Hard,
    /// The same, but the lines that start inside are moved to the right.
    Indent(Box<Doc>),
    /// What should be on one line if it fits. `broken` says that it can't,
    /// because something inside always needs a new line, or because the
    /// source asked for it. A `whole` group is on one line only if everything
    /// inside is, down to the last value of a call. That is for the braces of
    /// a short block: `{ push(Entry {` with the rest on other lines would
    /// keep the `{` of the block on a line where it doesn't end.
    Group {
        doc: Box<Doc>,
        broken: bool,
        whole: bool,
    },
    /// Text that is there only if the group around it is broken, such as the
    /// comma after the last item of a list.
    IfBroken(&'static str),
    /// A comment at the end of a line. It is kept until the line ends, so
    /// that a `,` after its code still comes before it.
    Comment(String),
    /// One piece after another.
    Concat(Vec<Doc>),
    /// The values of a call whose last one may open on the first line and
    /// close on the last, as in `names.each(fn(name) {`. That form is `head`
    /// and `last`. `expanded` is the plain list, on one line or with one value
    /// on each line.
    Choice {
        head: Box<Doc>,
        last: Box<Doc>,
        expanded: Box<Doc>,
    },
}

impl Doc {
    pub(crate) fn text(text: impl Into<String>) -> Doc {
        Doc::Text(text.into())
    }

    pub(crate) fn indent(doc: Doc) -> Doc {
        Doc::Indent(Box::new(doc))
    }

    /// A group that is broken only if something inside has to be.
    pub(crate) fn group(doc: Doc) -> Doc {
        Doc::group_if(doc, false)
    }

    /// A group that is broken if `broken` says so, or something inside is.
    pub(crate) fn group_if(doc: Doc, broken: bool) -> Doc {
        let broken = broken || doc.is_broken();
        Doc::Group {
            doc: Box::new(doc),
            broken,
            whole: false,
        }
    }

    /// A group that is on one line only if all of its inside is. See
    /// [`Doc::Group`].
    pub(crate) fn whole_group_if(doc: Doc, broken: bool) -> Doc {
        let broken = broken || doc.is_broken();
        Doc::Group {
            doc: Box::new(doc),
            broken,
            whole: true,
        }
    }

    /// `first + second - third`, where `rest` is everything from the first
    /// operator on. The operators are a group of their own: all on one line,
    /// or a new line after each of them. The first value is not part of that
    /// group, so the question is asked where the first value ends. If that
    /// value needs several lines, the rest can still go on behind its last:
    ///
    /// ```text
    /// let count = words
    ///   .filter(is_long)
    ///   .length() + 1
    /// ```
    ///
    /// It also means that the answer is the same when the result is
    /// formatted again, whether the first value was spread out or not.
    pub(crate) fn operators(first: Doc, rest: Doc) -> Doc {
        Doc::Concat(vec![first, Doc::group(Doc::indent(rest))])
    }

    /// Whether this needs more than one line, whatever the width. A group
    /// remembers its answer, so a walk stops there and stays cheap.
    pub(crate) fn is_broken(&self) -> bool {
        match self {
            Doc::Hard | Doc::Comment(_) => true,
            Doc::Text(_) | Doc::Line | Doc::Soft | Doc::IfBroken(_) => false,
            Doc::Indent(doc) => doc.is_broken(),
            Doc::Group { broken, .. } => *broken,
            Doc::Concat(docs) => docs.iter().any(Doc::is_broken),
            // A choice has a form whose first line stays where it is, so the
            // groups around it are free to stay on that line.
            Doc::Choice { .. } => false,
        }
    }

    /// The same, with its last group broken open. `None` if it doesn't end
    /// with a group.
    pub(crate) fn opened(&self) -> Option<Doc> {
        match self {
            Doc::Group { doc, whole, .. } => Some(Doc::Group {
                doc: doc.clone(),
                broken: true,
                whole: *whole,
            }),
            Doc::Concat(docs) => {
                let (last, start) = docs.split_last()?;
                let mut docs = start.to_vec();
                docs.push(last.opened()?);
                Some(Doc::Concat(docs))
            }
            _ => None,
        }
    }

    /// Whether this is nothing but closing brackets and the like, so that
    /// what stands before it is the end of the code around it.
    fn only_closes(&self) -> bool {
        match self {
            Doc::Text(text) => text
                .chars()
                .all(|c| matches!(c, ')' | ']' | '}' | '?' | ',')),
            Doc::Line | Doc::Soft | Doc::Hard | Doc::IfBroken(_) | Doc::Comment(_) => true,
            Doc::Indent(doc) | Doc::Group { doc, .. } => doc.only_closes(),
            Doc::Concat(docs) => docs.iter().all(Doc::only_closes),
            Doc::Choice { .. } => false,
        }
    }

    /// The text on one line. `None` if it needs more than one.
    pub(crate) fn on_one_line(&self) -> Option<String> {
        let mut out = String::new();
        self.write_flat(&mut out).then_some(out)
    }

    fn write_flat(&self, out: &mut String) -> bool {
        match self {
            Doc::Text(text) => out.push_str(text),
            Doc::Line => out.push(' '),
            Doc::Soft | Doc::IfBroken(_) => {}
            Doc::Hard | Doc::Comment(_) => return false,
            Doc::Indent(doc) => return doc.write_flat(out),
            Doc::Group { doc, broken, .. } => return !broken && doc.write_flat(out),
            Doc::Concat(docs) => return docs.iter().all(|doc| doc.write_flat(out)),
            Doc::Choice { expanded, .. } => return expanded.write_flat(out),
        }
        true
    }
}

/// One line of the result. The comment at its end is kept apart, so that the
/// comments of lines below each other can be lined up.
#[derive(Debug, Default)]
pub(crate) struct Line {
    pub code: String,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// On one line.
    Flat,
    /// Each break of the group is a new line.
    Broken,
}

/// A piece that is still to print: how far its lines are moved to the right,
/// the mode of the group around it, and the piece.
type Todo<'a> = (usize, Mode, &'a Doc);

/// Decides where the lines end.
pub(crate) fn print(doc: &Doc) -> Vec<Line> {
    let mut printer = Printer::default();
    // A list of pieces to print, and not a function that calls itself, so
    // that the pieces still to come can be looked at: whether a group fits
    // depends on what follows it on the same line.
    let mut todo: Vec<Todo> = vec![(0, Mode::Broken, doc)];
    while let Some((indent, mode, doc)) = todo.pop() {
        match doc {
            Doc::Text(text) => printer.write(text),
            Doc::Line if mode == Mode::Flat => printer.write(" "),
            Doc::Soft if mode == Mode::Flat => {}
            Doc::Line | Doc::Soft | Doc::Hard => printer.new_line(indent),
            Doc::Indent(doc) => todo.push((indent + INDENT, mode, doc)),
            Doc::Group {
                doc: inner,
                broken,
                whole,
            } => {
                let room = printer.room();
                // Also asked inside of a group that is on one line: something
                // before this may have needed new lines all the same.
                let is_flat = !broken
                    && (!whole || fits_whole(room, inner))
                    && fits(room, &[(Mode::Flat, doc)], &todo);
                let mode = match is_flat {
                    true => Mode::Flat,
                    false => Mode::Broken,
                };
                todo.push((indent, mode, inner));
            }
            Doc::IfBroken(text) if mode == Mode::Broken => printer.write(text),
            Doc::IfBroken(_) => {}
            Doc::Comment(text) => printer.comment = Some(text.clone()),
            Doc::Concat(docs) => todo.extend(docs.iter().rev().map(|doc| (indent, mode, doc))),
            Doc::Choice {
                head,
                last,
                expanded,
            } => {
                let room = printer.room();
                let on_one_line =
                    !expanded.is_broken() && fits(room, &[(Mode::Flat, expanded)], &todo);
                if on_one_line {
                    todo.push((indent, Mode::Flat, expanded));
                } else if starts_to_fit(room, head, last) {
                    todo.push((indent, Mode::Broken, last));
                    todo.push((indent, Mode::Flat, head));
                } else if let Doc::Group { doc, .. } = &**expanded {
                    todo.push((indent, Mode::Broken, doc));
                } else {
                    todo.push((indent, Mode::Broken, expanded));
                }
            }
        }
    }
    printer.finish()
}

#[derive(Debug, Default)]
struct Printer {
    lines: Vec<Line>,
    /// The line that is being written.
    code: String,
    comment: Option<String>,
    /// How many columns the line has so far, with the indent that it will
    /// get when its first text arrives.
    column: usize,
    /// The indent of the line, which is written only together with text, so
    /// that an empty line stays empty.
    indent: usize,
}

impl Printer {
    fn write(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.code.is_empty() {
            self.code.push_str(&" ".repeat(self.indent));
        }
        self.code.push_str(text);
        self.column += width(text);
    }

    fn new_line(&mut self, indent: usize) {
        let code = std::mem::take(&mut self.code);
        self.lines.push(Line {
            code: code.trim_end().to_string(),
            comment: self.comment.take(),
        });
        self.indent = indent;
        self.column = indent;
    }

    /// How many columns are left on the line.
    fn room(&self) -> isize {
        WIDTH as isize - self.column as isize
    }

    fn finish(mut self) -> Vec<Line> {
        if !self.code.is_empty() || self.comment.is_some() {
            self.new_line(0);
        }
        self.lines
    }
}

/// How many columns a text takes. Counting characters is right for code. Only
/// text in strings and comments can be wider or narrower, and there a line
/// that is a little off does no harm.
fn width(text: &str) -> usize {
    text.chars().count()
}

/// Whether `first` and what follows it on the same line fit into `room`
/// columns. `rest` are the pieces that come after `first`, the next one last.
fn fits(room: isize, first: &[(Mode, &Doc)], rest: &[Todo]) -> bool {
    measure(room, first, rest, false)
}

/// Whether the start of a call fits, up to the place where its last value
/// opens. Everything before that place has to be on one line.
fn starts_to_fit(room: isize, head: &Doc, last: &Doc) -> bool {
    measure(room, &[(Mode::Flat, head), (Mode::Broken, last)], &[], true)
}

/// Whether all of `doc` fits on one line of `room` columns.
fn fits_whole(room: isize, doc: &Doc) -> bool {
    measure(room, &[(Mode::Flat, doc)], &[], true)
}

/// Walks through the pieces until the line ends or the room runs out. With
/// `strict`, a group that could still break counts as one line. Without it,
/// such a group gets the benefit of the doubt, because it is measured again
/// when its turn comes.
fn measure(mut room: isize, first: &[(Mode, &Doc)], rest: &[Todo], strict: bool) -> bool {
    let mut todo: Vec<(Mode, &Doc)> = first.iter().rev().copied().collect();
    // The next piece of `rest` is its last, so this many are still to come.
    let mut left = rest.len();
    loop {
        let Some((mode, doc)) = todo.pop() else {
            match left.checked_sub(1) {
                Some(next) => {
                    let (_, mode, doc) = rest[next];
                    todo.push((mode, doc));
                    left = next;
                }
                None => return true,
            }
            continue;
        };
        match doc {
            Doc::Text(text) => room -= width(text) as isize,
            Doc::Line if mode == Mode::Flat => room -= 1,
            Doc::Soft if mode == Mode::Flat => {}
            Doc::Line | Doc::Soft | Doc::Hard => return true,
            Doc::Indent(doc) => todo.push((mode, doc)),
            Doc::Group {
                doc, broken: true, ..
            } => todo.push((Mode::Broken, doc)),
            // Such a group opens if its inside doesn't fit, and then the line
            // ends behind its first piece.
            Doc::Group {
                doc, whole: true, ..
            } => match fits_whole(room, doc) {
                true if strict || mode == Mode::Flat => todo.push((Mode::Flat, doc)),
                false if strict || mode == Mode::Flat => return false,
                // Further along a line that is free to end: the group stays
                // on the line if what follows it fits too. That is what
                // `print` asks when it gets there. If not, it opens.
                true => {
                    let mut flat = vec![(Mode::Flat, &**doc)];
                    flat.extend(todo.iter().rev().copied());
                    if measure(room, &flat, &rest[..left], false) {
                        return true;
                    }
                    todo.push((Mode::Broken, doc));
                }
                false => todo.push((Mode::Broken, doc)),
            },
            Doc::Group { doc, .. } if strict => todo.push((Mode::Flat, doc)),
            Doc::Group { doc, .. } => todo.push((mode, doc)),
            Doc::IfBroken(text) if mode == Mode::Broken => room -= width(text) as isize,
            Doc::IfBroken(_) | Doc::Comment(_) => {}
            Doc::Concat(docs) => todo.extend(docs.iter().rev().map(|doc| (mode, doc))),
            // Where everything has to be on one line, so does the call.
            Doc::Choice { expanded, .. }
                if strict && (mode == Mode::Flat || !expanded.is_broken()) =>
            {
                if expanded.is_broken() {
                    return false;
                }
                todo.push((Mode::Flat, expanded));
            }
            // A call further along the line, in a group that is already
            // broken: the line ends at the latest behind its `(`.
            Doc::Choice { .. } if mode == Mode::Broken => return room >= 1,
            // A call at the end of what is measured, with nothing but closing
            // brackets behind it. Its line may end where the last value
            // opens. That is the question that `print` asks when it gets to
            // the call, so the groups around the call get the same answer.
            // Formatting the result again then changes nothing: a call that
            // had to be spread out breaks the groups around it both times.
            Doc::Choice { head, last, .. } if todo.iter().all(|(_, doc)| doc.only_closes()) => {
                return starts_to_fit(room, head, last);
            }
            // A call with more code behind it has to fit on the line.
            Doc::Choice { expanded, .. } => {
                if expanded.is_broken() {
                    return false;
                }
                todo.push((Mode::Flat, expanded));
            }
        }
        if room < 0 {
            return false;
        }
    }
}

/// Joins the lines. Comments at the ends of lines that follow each other
/// start in the same column, as in:
///
/// ```text
/// print(before)  // [1, 2, 3]
/// print(after)   // [1, 2, 3, 4]
/// ```
pub(crate) fn join(lines: &[Line]) -> String {
    let mut out = String::new();
    let has_comment = |line: &Line| line.comment.is_some() && !line.code.is_empty();
    for run in lines.chunk_by(|a, b| has_comment(a) && has_comment(b)) {
        let column = run.iter().map(|line| width(&line.code)).max().unwrap_or(0);
        for line in run {
            out.push_str(&line.code);
            if let Some(comment) = &line.comment {
                if !line.code.is_empty() {
                    let gap = column - width(&line.code) + 2;
                    out.push_str(&" ".repeat(gap));
                }
                out.push_str(comment);
            }
            out.push('\n');
        }
    }
    out
}
