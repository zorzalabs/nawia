//! Makes sure that every bracket has a partner, before the parser starts.
//!
//! A missing `}` is usually noticed only at the end of the file, far away from
//! the mistake, and the parser would be lost by then. So the brackets are
//! matched first. This pass adds the missing ones at the most likely place and
//! takes out the ones that close nothing. The parser then always sees balanced
//! brackets, and can jump over a group that it doesn't understand.

use nawia_diagnostics::{Diagnostic, Edit, Span};

use super::errors;
use crate::{Token, TokenKind};

/// Tokens in which every bracket has a partner.
#[derive(Debug)]
pub(super) struct Balanced {
    pub tokens: Vec<Token>,
    /// For each token that opens something, also a string, the index of the
    /// one that closes it. For all others 0.
    pub partners: Vec<usize>,
    /// For each token, its index before. An added one has that of the next.
    pub originals: Vec<usize>,
    pub diagnostics: Vec<Diagnostic>,
    /// For each `}` that closed nothing and was taken out, the index of the
    /// token behind it.
    pub extra_braces: Vec<usize>,
    /// The same for every kind of closing bracket.
    pub extra_closers: Vec<usize>,
}

/// The token that closes what this one opens.
fn closer_of(kind: &TokenKind) -> Option<TokenKind> {
    Some(match kind {
        TokenKind::LeftParen => TokenKind::RightParen,
        TokenKind::LeftBracket => TokenKind::RightBracket,
        TokenKind::LeftBrace => TokenKind::RightBrace,
        TokenKind::InterpolationStart => TokenKind::InterpolationEnd,
        _ => return None,
    })
}

/// How a closing bracket is written.
pub(super) fn closer_text(kind: &TokenKind) -> &'static str {
    match kind {
        TokenKind::RightParen => ")",
        TokenKind::RightBracket => "]",
        _ => "}",
    }
}

/// Where a token stands on its line.
#[derive(Debug, Clone, Copy)]
struct Place {
    /// How many spaces or tabs its line starts with.
    indent: usize,
    /// Whether it is the first token on the line.
    starts_line: bool,
}

/// A bracket that is still open.
#[derive(Debug, Clone, Copy)]
struct Open {
    token: usize,
    /// How many `(` and `[` are open since the last `{`, and how many `{` since
    /// the last string. They say at once whether a closing bracket has a
    /// partner, without a search.
    parens: usize,
    squares: usize,
    braces: usize,
}

#[derive(Debug, Default)]
struct Matches {
    closers: Vec<Option<usize>>,
    /// Brackets that are never closed, and the token where that was noticed.
    unclosed: Vec<(usize, usize)>,
    /// Brackets that close nothing, and what was open then.
    extra: Vec<(usize, Option<usize>)>,
}

pub(super) fn balance(source: &str, mut tokens: Vec<Token>) -> Balanced {
    let places = places(source, &tokens);
    let mut matches = match_brackets(&tokens, &places, 0);

    // When a `}` is missing, plain counting blames the first `{` of the file.
    // The indentation usually shows the right one. It is used only now that we
    // know something is wrong: a correct program may be indented in any way.
    let missing = (matches.unclosed.iter())
        .filter(|&&(open, _)| tokens[open].kind == TokenKind::LeftBrace)
        .count();
    if missing > 0 {
        let better = match_brackets(&tokens, &places, missing);
        if better.extra.len() <= matches.extra.len() {
            matches = better;
        }
    }

    let mut diagnostics = Vec::new();
    // `(a]` is one mistake: the wrong bracket and not a missing and an extra.
    let mut unclosed: Vec<Option<usize>> = vec![None; tokens.len()];
    for &(open, noticed) in &matches.unclosed {
        unclosed[open] = Some(noticed);
    }
    matches.extra.retain(|&(token, open)| {
        let Some(open) = open.filter(|&open| unclosed[open].is_some()) else {
            return true;
        };
        let Some(closer) = closer_of(&tokens[open].kind) else {
            return true;
        };
        unclosed[open] = None;
        matches.closers[open] = Some(token);
        diagnostics.push(errors::wrong_closer(
            tokens[token].span,
            closer_text(&tokens[token].kind),
            tokens[open].span,
            closer_text(&closer),
        ));
        tokens[token].kind = closer;
        false
    });

    // Where the missing brackets go. Later ones first, because a bracket has
    // to close after everything that was opened in it.
    let mut ends = matches.closers;
    let mut missing: Vec<(usize, usize)> = Vec::new();
    for open in (0..tokens.len()).rev() {
        if let Some(noticed) = unclosed[open] {
            let end = match tokens[open].kind {
                TokenKind::LeftBrace => noticed,
                _ => likely_end(&tokens, &ends, &unclosed, open, noticed),
            };
            ends[open] = Some(end);
            missing.push((end, open));
        }
    }
    missing.sort_by_key(|&(end, open)| (end, std::cmp::Reverse(open)));

    for group in missing.chunk_by(|a, b| a.0 == b.0) {
        // If the lexer had to end the code in a string, that is the mistake.
        let end = &tokens[group[0].0];
        if end.kind != TokenKind::InterpolationEnd || !end.span.is_empty() {
            diagnostics.push(unclosed_error(source, &tokens, group));
        }
    }
    for group in matches
        .extra
        .chunk_by(|a, b| a.0 + 1 == b.0 && tokens[a.0].kind == tokens[b.0].kind)
    {
        let spans: Vec<Span> = group.iter().map(|&(token, _)| tokens[token].span).collect();
        diagnostics.push(errors::extra_closer(
            closer_text(&tokens[group[0].0].kind),
            &spans,
        ));
    }

    let mut missing = missing.into_iter().peekable();
    let mut extra = matches.extra.into_iter().map(|(token, _)| token).peekable();
    let mut extra_braces = Vec::new();
    let mut extra_closers = Vec::new();
    let mut balanced: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut originals = Vec::with_capacity(tokens.len());
    let mut newline = false;
    let closers: Vec<Option<TokenKind>> = tokens.iter().map(|t| closer_of(&t.kind)).collect();
    for (index, mut token) in tokens.into_iter().enumerate() {
        while let Some((_, open)) = missing.next_if(|&(end, _)| end == index) {
            let at = balanced.last().map_or(0, |token| token.span.end);
            balanced.extend(closers[open].clone().map(|kind| Token {
                kind,
                span: Span::at(at),
                newline_before: false,
            }));
            originals.push(index);
        }
        if extra.next_if_eq(&index).is_some() {
            extra_closers.push(balanced.len());
            if token.kind == TokenKind::RightBrace {
                extra_braces.push(balanced.len());
            }
            newline |= token.newline_before;
            continue;
        }
        token.newline_before |= std::mem::take(&mut newline);
        balanced.push(token);
        originals.push(index);
    }

    Balanced {
        partners: partners(&balanced),
        tokens: balanced,
        originals,
        diagnostics,
        extra_braces,
        extra_closers,
    }
}

fn places(source: &str, tokens: &[Token]) -> Vec<Place> {
    let mut end = 0;
    let mut indent = 0;
    let mut places = Vec::with_capacity(tokens.len());
    for token in tokens {
        let gap = source.get(end..token.span.start).unwrap_or("");
        let line = gap.rfind('\n').map(|newline| &gap[newline + 1..]);
        if let Some(line) = line {
            indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        }
        places.push(Place {
            indent,
            starts_line: line.is_some(),
        });
        end = token.span.end;
    }
    places
}

/// Finds the partner of each bracket. `by_indent` says how many missing `}`
/// may be guessed from the indentation.
fn match_brackets(tokens: &[Token], places: &[Place], mut by_indent: usize) -> Matches {
    let mut matches = Matches {
        closers: vec![None; tokens.len()],
        ..Matches::default()
    };
    let mut open: Vec<Open> = Vec::new();
    // The positions in `open` of all `{` and of the `{` in strings.
    let mut braces: Vec<usize> = Vec::new();
    // How many tokens of the same kind follow each other from here on.
    let mut runs = vec![1; tokens.len()];
    for index in (1..tokens.len()).rev() {
        if tokens[index - 1].kind == tokens[index].kind {
            runs[index - 1] = runs[index] + 1;
        }
    }

    for (index, token) in tokens.iter().enumerate() {
        while by_indent > 0
            && let Some(&brace) = braces.last()
            && block_ends_before(tokens, places, open[brace].token, index)
        {
            let unclosed = open.drain(brace..).map(|o| (o.token, index));
            matches.unclosed.extend(unclosed);
            braces.pop();
            by_indent -= 1;
        }

        let last = open.last().copied();
        let (parens, squares, depth) = last.map_or((0, 0, 0), |o| (o.parens, o.squares, o.braces));
        let last_is = |kind| last.is_some_and(|last| tokens[last.token].kind == kind);
        let mut push = |parens, squares, braces| {
            open.push(Open {
                token: index,
                parens,
                squares,
                braces,
            });
        };
        let has_partner = match token.kind {
            TokenKind::LeftParen => {
                push(parens + 1, squares, depth);
                continue;
            }
            TokenKind::LeftBracket => {
                push(parens, squares + 1, depth);
                continue;
            }
            TokenKind::LeftBrace => {
                push(0, 0, depth + 1);
                braces.push(open.len() - 1);
                continue;
            }
            TokenKind::InterpolationStart => {
                push(0, 0, 0);
                braces.push(open.len() - 1);
                continue;
            }
            // In `([a))` there are more `)` than `(`, so the first one was
            // meant to be a `]`.
            TokenKind::RightParen => {
                parens > 0 && (last_is(TokenKind::LeftParen) || runs[index] <= parens)
            }
            TokenKind::RightBracket => {
                squares > 0 && (last_is(TokenKind::LeftBracket) || runs[index] <= squares)
            }
            TokenKind::RightBrace => depth > 0,
            // The lexer makes sure of that.
            TokenKind::InterpolationEnd => true,
            TokenKind::Eof => {
                matches
                    .unclosed
                    .extend(open.drain(..).map(|o| (o.token, index)));
                continue;
            }
            _ => continue,
        };
        if !has_partner {
            // Only `(` and `[` are mixed up. A `}` belongs to something bigger.
            let top = last.map(|o| o.token).filter(|&top| {
                token.kind != TokenKind::RightBrace
                    && !matches!(
                        tokens[top].kind,
                        TokenKind::LeftBrace | TokenKind::InterpolationStart
                    )
            });
            matches.extra.push((index, top));
            continue;
        }
        while let Some(inner) = open.pop() {
            if braces.last() == Some(&open.len()) {
                braces.pop();
            }
            if closer_of(&tokens[inner.token].kind).as_ref() == Some(&token.kind) {
                matches.closers[inner.token] = Some(index);
                break;
            }
            matches.unclosed.push((inner.token, index));
        }
    }
    matches
}

/// Whether the indentation says that the block ended before this token.
fn block_ends_before(tokens: &[Token], places: &[Place], open: usize, index: usize) -> bool {
    let (block, here) = (places[open], places[index]);
    if tokens[open].kind != TokenKind::LeftBrace || !here.starts_line {
        return false;
    }
    let kind = &tokens[index].kind;
    if *kind == TokenKind::RightBrace {
        return here.indent < block.indent;
    }
    let is_indented = places
        .get(open + 1)
        .is_some_and(|first| first.starts_line && first.indent > block.indent);
    // In `names.each(fn(name) {`, the `)` closes the call around the block.
    let closes_outside = matches!(kind, TokenKind::RightParen | TokenKind::RightBracket);
    here.indent <= block.indent
        && (starts_declaration(tokens, index)
            || is_indented && (closes_outside || !kind.continues_line()))
}

/// Whether a declaration starts here. A `fn` without a name is a closure.
pub(super) fn starts_declaration(tokens: &[Token], index: usize) -> bool {
    match tokens[index].kind {
        TokenKind::Struct | TokenKind::Enum => true,
        TokenKind::Fn => tokens
            .get(index + 1)
            .is_some_and(|next| matches!(next.kind, TokenKind::Lower | TokenKind::Upper)),
        _ => false,
    }
}

/// The token before which a missing `)` or `]` most likely belongs.
fn likely_end(
    tokens: &[Token],
    ends: &[Option<usize>],
    unclosed: &[Option<usize>],
    open: usize,
    noticed: usize,
) -> usize {
    let before = |distance| open.checked_sub(distance).map(|index| &tokens[index].kind);
    // In `if (a && b {` and `fn add(a: Int {` it belongs before the `{`.
    let is_condition = matches!(
        before(1),
        Some(TokenKind::If | TokenKind::While | TokenKind::Match | TokenKind::In)
    );
    let is_function = before(1) == Some(&TokenKind::Fn) || before(2) == Some(&TokenKind::Fn);
    let mut index = open + 1;
    while index < noticed {
        let token = &tokens[index];
        let after_value = tokens[index - 1].kind.ends_expression();
        let is_end = match token.kind {
            TokenKind::LeftBrace => is_function || is_condition && after_value,
            TokenKind::Arrow => is_function,
            TokenKind::Let | TokenKind::Var | TokenKind::While | TokenKind::For => {
                token.newline_before
            }
            // Otherwise at the end of a line that could be complete.
            _ => token.newline_before && after_value && !token.kind.continues_line(),
        };
        if is_end || token.newline_before && starts_declaration(tokens, index) {
            return index;
        }
        index = match ends[index] {
            Some(end) if unclosed[index].is_some() => end,
            Some(end) => end + 1,
            None => index + 1,
        };
    }
    noticed
}

/// One error for all brackets that are missing at the same place.
fn unclosed_error(source: &str, tokens: &[Token], missing: &[(usize, usize)]) -> Diagnostic {
    let (end, first) = missing[0];
    let last = &tokens[end - 1];
    let is_brace = tokens[first].kind == TokenKind::LeftBrace;
    let at = if is_brace {
        // Behind a comment at the end of the line.
        let rest = &source[last.span.end..];
        let line = rest.split('\n').next().unwrap_or("");
        last.span.end + line.trim_end().len()
    } else {
        last.span.end
    };
    let mut text = String::new();
    for &(_, open) in missing {
        let opening = &tokens[open];
        if opening.kind == TokenKind::LeftBrace {
            let same_line =
                !source[opening.span.end..last.span.end.max(opening.span.end)].contains('\n');
            match same_line {
                true => text.push(' '),
                false => {
                    text.push('\n');
                    text.push_str(errors::indentation(source, opening.span.start));
                }
            }
        }
        if let Some(closer) = closer_of(&opening.kind) {
            text.push_str(closer_text(&closer));
        }
    }
    let opened: Vec<(&str, Span)> = missing
        .iter()
        .map(|&(_, open)| {
            let span = tokens[open].span;
            (&source[span.start..span.end], span)
        })
        .collect();
    errors::unclosed(&opened, Edit::new(Span::at(at), text))
}

/// The partners in tokens that are balanced already.
fn partners(tokens: &[Token]) -> Vec<usize> {
    let mut partners = vec![0; tokens.len()];
    let mut open = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::LeftParen
            | TokenKind::LeftBracket
            | TokenKind::LeftBrace
            | TokenKind::InterpolationStart
            | TokenKind::StringStart => open.push(index),
            TokenKind::RightParen
            | TokenKind::RightBracket
            | TokenKind::RightBrace
            | TokenKind::InterpolationEnd
            | TokenKind::StringEnd => {
                if let Some(opening) = open.pop() {
                    partners[opening] = index;
                }
            }
            _ => {}
        }
    }
    debug_assert!(open.is_empty(), "all brackets have a partner now");
    partners
}
