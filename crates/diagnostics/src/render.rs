//! Turns a diagnostic into text for a terminal.
//!
//! The layout is described in `docs/DESIGN.md` §3. The work happens in two
//! steps: spans become [`Segment`]s, pieces of one line each, and then every
//! line is printed with the marks for its segments below it. Suggested fixes
//! use the same code, on the text as it would look after the fix.

use std::collections::BTreeMap;

use unicode_width::UnicodeWidthStr;

use crate::{Diagnostic, Edit, Position, Severity, SourceFile, Span};

/// Whether to use terminal colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    /// Use ANSI colour codes.
    On,
    /// Plain text.
    Off,
}

/// Explanations are wrapped to this many columns, without the indent.
const TEXT_WIDTH: usize = 76;

/// A span over more lines than this shows only its first and last line.
const MAX_SPAN_LINES: usize = 4;

/// A fix that changes more lines than this shows only the first ones.
const MAX_FIX_LINES: usize = 3;

/// If more spots than this explain the main one, only the first ones are shown.
const MAX_OTHER_LABELS: usize = 3;

/// How a tab looks. Terminals disagree about tabs, so we never print one.
const TAB: &str = "    ";

/// A line of code wider than this is not printed in full. One huge line, as
/// in a file that a program wrote, would push the message off the screen.
const MAX_CODE_WIDTH: usize = 100;

/// How many columns are shown of a line that is too wide.
const CUT_WIDTH: usize = 72;

/// Stands for the part of a line that is left out.
const CUT: &str = "...";

/// Renders one diagnostic. The text ends with a newline.
pub fn render(file: &SourceFile, diagnostic: &Diagnostic, color: Color) -> String {
    render_narrow(file, diagnostic, color, TEXT_WIDTH)
}

/// The same, with the explanation and the `help:` lines wrapped to `width`
/// columns, for a screen narrower than a terminal, such as a phone. Lines of
/// code stay as they are, so that the marks below them still fit.
pub fn render_narrow(
    file: &SourceFile,
    diagnostic: &Diagnostic,
    color: Color,
    width: usize,
) -> String {
    let mut out = Output {
        text: String::new(),
        color,
    };
    let (word, severity_style) = match diagnostic.severity {
        Severity::Error => ("error", Style::Error),
        Severity::Warning => ("warning", Style::Warning),
        Severity::Panic => ("panic", Style::Error),
    };
    let code = match diagnostic.code {
        "" => String::new(),
        code => format!("[{code}]"),
    };
    out.styled(severity_style, &format!("{word}{code}"));
    out.styled(Style::Bold, &format!(": {}", visible(&diagnostic.title)));
    out.end_line();
    out.end_line();

    let main = visible_span(file, diagnostic.main.span);
    let Position { line, column } = file.position(main.start);
    out.styled(
        Style::Quiet,
        &format!("  {}:{line}:{column}", visible(file.name())),
    );
    out.end_line();
    out.end_line();

    let mut snippet = Snippet::new(file, 1);
    for &span in &diagnostic.context {
        snippet.show(visible_span(file, span));
    }
    let shown = diagnostic.others.len().min(MAX_OTHER_LABELS);
    let (shown, hidden) = diagnostic.others.split_at(shown);
    for label in shown {
        let span = visible_span(file, label.span);
        snippet.mark(span, '-', Style::Other, &label.text);
    }
    // The main label comes last, so its `^` wins where two labels overlap.
    snippet.mark(main, '^', severity_style, &diagnostic.main.text);
    let last_line = snippet.lines.keys().next_back().copied();
    snippet.more_below = hidden
        .iter()
        .any(|label| Some(file.line_index(file.clamp(label.span.start))) > last_line);
    snippet.print(&mut out);

    if let Some(explanation) = &diagnostic.explanation {
        out.end_line();
        for paragraph in explanation.split('\n') {
            let paragraph = visible(paragraph);
            let lines = match diagnostic.as_written {
                true => vec![paragraph],
                false => wrap(&paragraph, width),
            };
            for line in lines {
                out.plain(&format!("  {line}"));
                out.end_line();
            }
        }
    }

    for help in &diagnostic.help {
        out.end_line();
        let text = format!("help: {}", visible(&help.message));
        for (i, line) in wrap(&text, width).iter().enumerate() {
            out.plain("  ");
            match line.strip_prefix("help:") {
                Some(rest) if i == 0 => {
                    out.styled(Style::Fix, "help:");
                    out.plain(rest);
                }
                _ => out.plain(line),
            }
            out.end_line();
        }
        if !help.edits.is_empty() {
            out.end_line();
            print_fix(&mut out, file, &help.edits);
        }
    }
    out.text
}

/// Shows the lines that `edits` change, the way they look afterwards.
fn print_fix(out: &mut Output, file: &SourceFile, edits: &[Edit]) {
    let mut edits: Vec<(Span, &str)> = edits
        .iter()
        .map(|e| {
            let start = file.clamp(e.span.start);
            let end = file.clamp(e.span.end).max(start);
            (Span::new(start, end), e.replacement.as_str())
        })
        .collect();
    edits.sort_by_key(|(span, _)| (span.start, span.end));

    let mut lines: Vec<usize> = edits
        .iter()
        .map(|(span, _)| file.line_index(span.start))
        .collect();
    lines.dedup();
    let hidden = lines.len() > MAX_FIX_LINES;
    if hidden {
        let last_shown = lines[MAX_FIX_LINES - 1];
        edits.retain(|(span, _)| file.line_index(span.start) <= last_shown);
    }
    let (Some(first), Some(last)) = (edits.first(), edits.last()) else {
        return;
    };

    // Only the part between the first and the last edit is rebuilt, so a small
    // fix in a huge file stays cheap.
    let first_line = file.line_index(first.0.start);
    let window_end = file.line_span(file.line_index(last.0.end)).end;
    let mut done = file.line_span(first_line).start;
    let mut text = String::new();
    let mut changed = Vec::new();
    for (span, replacement) in edits {
        if span.start < done {
            debug_assert!(false, "the edits of a fix must not overlap");
            continue;
        }
        text.push_str(&file.text()[done..span.start]);
        let start = text.len();
        text.push_str(replacement);
        changed.push(Span::new(start, text.len()));
        done = span.end;
    }
    text.push_str(&file.text()[done..window_end.max(done)]);

    let fixed = SourceFile::new(file.name(), text);
    let mut snippet = Snippet::new(&fixed, first_line + 1);
    for span in changed {
        // A deletion leaves nothing to underline, but its line is still shown.
        if fixed.slice(span).trim().is_empty() {
            snippet.show(span);
            // A new line without an indent: what follows it is worth seeing.
            snippet.show(Span::at(span.end));
        } else {
            snippet.mark(span, '~', Style::Fix, "");
        }
    }
    snippet.more_below = hidden;
    snippet.print(out);
}

/// Moves a span to where the reader can see something. "The end of the file"
/// is usually an empty line below the code, so errors there point just after
/// the last piece of code.
fn visible_span(file: &SourceFile, span: Span) -> Span {
    let start = file.clamp(span.start);
    let end = file.clamp(span.end).max(start);
    let code_end = file.text().trim_end().len();
    if start == file.text().len() && code_end > 0 {
        Span::at(code_end)
    } else {
        Span::new(start, end)
    }
}

/// The part of a mark that falls on one line. Columns start at 0 and count
/// terminal cells, not characters.
#[derive(Clone)]
struct Segment {
    start: usize,
    end: usize,
    mark: char,
    style: Style,
    text: String,
}

/// Some lines of a file, with marks.
struct Snippet<'a> {
    file: &'a SourceFile,
    first_number: usize,
    lines: BTreeMap<usize, Vec<Segment>>,
    more_below: bool,
}

impl<'a> Snippet<'a> {
    /// `first_number` is the line number to show for the file's first line.
    fn new(file: &'a SourceFile, first_number: usize) -> Self {
        Snippet {
            file,
            first_number,
            lines: BTreeMap::new(),
            more_below: false,
        }
    }

    /// The first and last line of a span. A line ending belongs to its line.
    fn line_range(&self, span: Span) -> (usize, usize) {
        let first = self.file.line_index(span.start);
        let last = match span.is_empty() {
            true => first,
            false => self.file.line_index(span.end - 1),
        };
        (first, last)
    }

    fn show(&mut self, span: Span) {
        let (first, last) = self.line_range(span);
        for line in [first, last] {
            self.lines.entry(line).or_default();
        }
    }

    fn mark(&mut self, span: Span, mark: char, style: Style, text: &str) {
        let (first, last) = self.line_range(span);
        for line in first..=last {
            if last - first >= MAX_SPAN_LINES && line != first && line != last {
                continue;
            }
            let content = self.file.line_span(line);
            let code = self.file.slice(content);
            let segments = self.lines.entry(line).or_default();
            if code.trim().is_empty() && first != last {
                continue;
            }
            // On its first line a span starts where it starts, and on the
            // others at the first character that isn't a space.
            let start = if line == first {
                span.start.min(content.end)
            } else {
                content.start + (code.len() - code.trim_start().len())
            };
            let end = if line == last {
                span.end.min(content.end)
            } else {
                content.start + code.trim_end().len()
            };
            let column = |offset: usize| {
                let before = &self.file.text()[content.start..offset];
                visible(before).width()
            };
            let start = column(start);
            segments.push(Segment {
                start,
                end: column(end).max(start + 1),
                mark,
                style,
                text: if line == last {
                    visible(text)
                } else {
                    String::new()
                },
            });
        }
    }

    fn print(self, out: &mut Output) {
        let Some(&last) = self.lines.keys().next_back() else {
            return;
        };
        let gutter = (last + self.first_number).to_string().len();
        let mut previous = None;
        for (&line, segments) in &self.lines {
            match previous {
                // A gap of one line is not worth hiding.
                Some(p) if line == p + 2 => {
                    self.print_code(out, p + 1, gutter, &[]);
                }
                Some(p) if line > p + 2 => print_gap(out),
                _ => {}
            }
            let window = self.print_code(out, line, gutter, segments);
            let segments: Vec<Segment> = segments.iter().map(|s| window.fit(s)).collect();
            print_marks(out, &segments, gutter);
            previous = Some(line);
        }
        if self.more_below {
            print_gap(out);
        }
    }

    /// Prints one line of code, or the part of it around the marks if it is
    /// too wide. The answer says which part that was.
    fn print_code(
        &self,
        out: &mut Output,
        line: usize,
        gutter: usize,
        segments: &[Segment],
    ) -> Window {
        let number = line + self.first_number;
        out.styled(Style::Quiet, &format!("  {number:>gutter$} |"));
        let code = visible(self.file.slice(self.file.line_span(line)));
        let window = Window::around(&code, segments);
        out.plain(" ");
        if window.from > 0 {
            out.styled(Style::Quiet, CUT);
        }
        match window.is_whole() {
            true => out.plain(&code),
            false => out.plain(&cells(&code, window.from, window.to)),
        }
        if window.to < window.width {
            out.styled(Style::Quiet, CUT);
        }
        out.end_line();
        window
    }
}

/// The part of a line that is printed: the columns from `from` up to `to`, of
/// `width` in all.
struct Window {
    from: usize,
    to: usize,
    width: usize,
}

impl Window {
    /// Picks the part of a line to print. A line that is not too wide is
    /// printed in full. Of a wider one, the part around its marks is.
    fn around(code: &str, segments: &[Segment]) -> Window {
        let width = code.width();
        let whole = Window {
            from: 0,
            to: width,
            width,
        };
        if width <= MAX_CODE_WIDTH {
            return whole;
        }
        let first = segments.iter().map(|s| s.start).min().unwrap_or(0);
        let last = segments.iter().map(|s| s.end).max().unwrap_or(0);
        // If the marks are too far apart to show them all, the main one
        // counts. It is the last in the list.
        let (first, last) = match segments.last() {
            Some(main) if last - first > CUT_WIDTH => (main.start, main.end),
            _ => (first, last),
        };
        let space = CUT_WIDTH.saturating_sub(last - first);
        let mut from = match space {
            // The start of a line says the most about it.
            _ if last <= CUT_WIDTH => 0,
            // A mark that is too wide itself is shown from its start, with a
            // few columns before it.
            0 if first < CUT_WIDTH / 2 => 0,
            0 => first - 8,
            space => first.saturating_sub(space / 2),
        };
        let to = (from + CUT_WIDTH).min(width);
        from = from.min(to.saturating_sub(CUT_WIDTH));
        // Leaving out less than the `...` takes up would help nobody.
        let from = if from <= CUT.len() { 0 } else { from };
        let to = if width - to <= CUT.len() { width } else { to };
        Window { from, to, width }
    }

    fn is_whole(&self) -> bool {
        self.from == 0 && self.to == self.width
    }

    /// Moves a mark to where its code is printed. A mark on code that is left
    /// out goes below the `...` that stands for it.
    fn fit(&self, segment: &Segment) -> Segment {
        let shift = if self.from > 0 { CUT.len() } else { 0 };
        let is_cut_after = self.to < self.width;
        // The column behind the code that is shown.
        let behind = shift + (self.to - self.from);
        let start = match segment.start {
            start if start < self.from => 0,
            start if is_cut_after && start > self.to => behind,
            start => start - self.from + shift,
        };
        let end = match segment.end {
            end if end <= self.from => shift,
            end if is_cut_after && end > self.to => behind + CUT.len(),
            end => end - self.from + shift,
        };
        Segment {
            start,
            end: end.max(start + 1),
            ..segment.clone()
        }
    }
}

/// The columns of `text` from `from` up to `to`. A wide character that lies
/// across one of the two ends becomes spaces, so that the marks below still
/// line up.
fn cells(text: &str, from: usize, to: usize) -> String {
    let ends: Vec<usize> = (text.char_indices().map(|(at, _)| at))
        .chain([text.len()])
        .collect();
    // Widths are measured on whole pieces of text and not letter by letter,
    // because some characters change the width of the one before them.
    let column = |at: usize| text[..at].width();
    let at = |index: usize| ends[index.min(ends.len() - 1)];
    let start = at(ends.partition_point(|&at| column(at) < from));
    let end = at(ends
        .partition_point(|&at| column(at) <= to)
        .saturating_sub(1))
    .max(start);
    let before = column(start).saturating_sub(from);
    let after = to.saturating_sub(column(end).max(from));
    let room = to.saturating_sub(from);
    format!(
        "{}{}{}",
        " ".repeat(before.min(room)),
        &text[start..end],
        " ".repeat(after.min(room))
    )
}

fn print_gap(out: &mut Output) {
    out.styled(Style::Quiet, "  ...");
    out.end_line();
}

/// Prints the underlines of one line and the texts that go with them.
///
/// The rightmost text goes next to its underline. The others hang below, so
/// that no two texts ever touch:
///
/// ```text
///   ---   ^^^^^ rightmost
///   |
///   another one
/// ```
fn print_marks(out: &mut Output, segments: &[Segment], gutter: usize) {
    let Some(width) = segments.iter().map(|s| s.end).max() else {
        return;
    };
    let mut cells = vec![None; width];
    for s in segments {
        cells[s.start..s.end].fill(Some((s.mark, s.style)));
    }

    let mut texts: Vec<&Segment> = segments.iter().filter(|s| !s.text.is_empty()).collect();
    texts.sort_by_key(|s| s.start);
    // The same mistake twice on one line needs its text only once.
    texts.dedup_by(|right, left| {
        let same = right.text == left.text;
        if same {
            std::mem::swap(right, left);
        }
        same
    });
    // A text fits next to its underline only if nothing comes after it.
    let beside = texts.pop_if(|s| s.end == width);
    print_mark_row(out, gutter, &cells, beside);

    if !texts.is_empty() {
        print_mark_row(out, gutter, &connectors(&texts), None);
    }
    while let Some(text) = texts.pop() {
        let mut cells = connectors(&texts);
        cells.resize(text.start, None);
        print_mark_row(out, gutter, &cells, Some(text));
    }
}

type Cell = Option<(char, Style)>;

/// Vertical lines from the underlines down to texts that are still to come.
fn connectors(texts: &[&Segment]) -> Vec<Cell> {
    let width = texts.iter().map(|s| s.start + 1).max().unwrap_or(0);
    let mut cells = vec![None; width];
    for text in texts {
        cells[text.start] = Some(('|', text.style));
    }
    cells
}

/// One row below the code. A text next to an underline gets a space before it,
/// and a hanging text starts exactly at its column.
fn print_mark_row(out: &mut Output, gutter: usize, cells: &[Cell], text: Option<&Segment>) {
    out.styled(Style::Quiet, &format!("  {:gutter$} |", ""));
    out.plain(" ");
    for run in cells.chunk_by(|a, b| a.map(|c| c.1) == b.map(|c| c.1)) {
        let chars: String = run
            .iter()
            .map(|c| c.map_or(' ', |(mark, _)| mark))
            .collect();
        match run[0] {
            Some((_, style)) => out.styled(style, &chars),
            None => out.plain(&chars),
        }
    }
    if let Some(segment) = text {
        if cells.len() == segment.end {
            out.plain(" ");
        }
        out.styled(segment.style, &segment.text);
    }
    out.end_line();
}

/// Makes text safe and clear to print. Control characters could mess up the
/// terminal, and invisible ones could hide what the code really says.
fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\t' => out.push_str(TAB),
            // Unicode has a picture for each of these, such as ␛ for escape.
            '\0'..='\x1f' => out.extend(char::from_u32(0x2400 + c as u32)),
            '\x7f' => out.push('␡'),
            '\u{80}'..='\u{9f}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}' => out.push('\u{fffd}'),
            _ => out.push(c),
        }
    }
    out
}

/// Breaks text between words, so that lines have at most `width` columns.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in words(text) {
        let line = lines.last_mut().expect("there is always a line");
        if line.is_empty() {
            line.push_str(word);
        } else if line.width() + 1 + word.width() <= width {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(word.to_string());
        }
    }
    lines
}

/// Code in backticks that is at most this wide stays on one line.
const MAX_CODE_WORD: usize = 60;

/// The pieces of a text that a line can break between. These are its words,
/// but a short piece of code between backticks counts as one word, because
/// `Point { x: 1 }` is hard to read when it is spread over two lines.
fn words(text: &str) -> Vec<&str> {
    let is_odd = |word: &str| word.matches('`').count() % 2 == 1;
    let mut words = Vec::new();
    let mut rest = text;
    loop {
        let first = rest.find(' ').unwrap_or(rest.len());
        let mut end = first;
        // The word opens a piece of code: look for the word that closes it.
        if is_odd(&rest[..first]) {
            let mut at = first;
            while at < rest.len() && at <= MAX_CODE_WORD * 4 {
                let next = rest[at + 1..].find(' ').map_or(rest.len(), |n| at + 1 + n);
                let closes = is_odd(&rest[at + 1..next]);
                at = next;
                if closes {
                    if rest[..at].width() <= MAX_CODE_WORD {
                        end = at;
                    }
                    break;
                }
            }
        }
        words.push(&rest[..end]);
        match rest[end..].strip_prefix(' ') {
            Some(after) => rest = after,
            None => return words,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Error,
    Warning,
    Bold,
    Other,
    Fix,
    Quiet,
}

impl Style {
    /// The ANSI code. Only the 16 basic colours, so that the reader's own
    /// terminal theme decides how they look.
    fn ansi(self) -> &'static str {
        match self {
            Style::Error => "1;31",
            Style::Warning => "1;33",
            Style::Bold => "1",
            Style::Other => "36",
            Style::Fix => "1;32",
            Style::Quiet => "2",
        }
    }
}

struct Output {
    text: String,
    color: Color,
}

impl Output {
    fn plain(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn styled(&mut self, style: Style, text: &str) {
        match self.color {
            Color::Off => self.plain(text),
            Color::On => {
                self.text
                    .push_str(&format!("\x1b[{}m{text}\x1b[0m", style.ansi()));
            }
        }
    }

    fn end_line(&mut self) {
        self.text.truncate(self.text.trim_end_matches(' ').len());
        self.text.push('\n');
    }
}
