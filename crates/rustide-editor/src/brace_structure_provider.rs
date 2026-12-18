//! The [`BraceStructureProvider`] type.

use std::collections::BTreeMap;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{StructureKind, StructureProvider, StructureRegion};

/// The most lines a construct's start is looked for above the line where it opens, so a pathological file costs a
/// bounded amount per region.
const MAXIMUM_CONTINUATION_LINES: usize = 64;

/// Line endings that say the statement or declaration goes on to the next line.
const CONTINUING_ENDINGS: [&str; 10] = [",", "(", "=", "=>", "&&", "||", "+", "-", "?", "."];

/// Line starts that say the line goes on with the statement or declaration above it.
const CONTINUING_STARTS: [&str; 8] = [":", ".", "?", "&&", "||", "+", "=>", "where "];

/// Finds regions by matching braces, parentheses and preprocessor directives, outside comments, strings and character
/// literals, for languages written with braces (C#, Rust, C, C++ and others) until a language service gives exact
/// regions. Braces make blocks, parentheses make lists, a list that ends a statement also makes a statement region,
/// and `#region` and `#if` lines make preprocessor blocks with their `#endregion` and `#endif` lines. When a brace
/// opens a line on its own, the line before it is the header, so a declaration keeps its glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BraceStructureProvider;

impl StructureProvider for BraceStructureProvider {
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        let (pairs, directives) = scan(snapshot);
        let pairs: Vec<(ByteOffset, ByteOffset, StructureKind)> =
            pairs.into_iter().filter(|(open, close, _)| snapshot.line_of(*open) < snapshot.line_of(*close)).collect();
        let mut list_opening_lines: BTreeMap<LineIndex, LineIndex> = BTreeMap::new();
        for (open, close, _) in pairs.iter().filter(|(_, _, kind)| *kind == StructureKind::List) {
            let opening = snapshot.line_of(*open);
            list_opening_lines.entry(snapshot.line_of(*close)).and_modify(|earliest| *earliest = (*earliest).min(opening)).or_insert(opening);
        }
        let mut regions = Vec::new();
        for (open, close, kind) in pairs {
            let line_start_of = |line: LineIndex| snapshot.line_start(line).unwrap_or_default();
            if kind == StructureKind::Block {
                let header = header_of(snapshot, open);
                let header_line = snapshot.line_of(header);
                let start = construct_start(snapshot, list_opening_lines.get(&header_line).copied().unwrap_or(header_line));
                regions.push(StructureRegion { header, start: line_start_of(start), open, close, kind });
                continue;
            }
            let start = line_start_of(construct_start(snapshot, snapshot.line_of(open)));
            regions.push(StructureRegion { header: line_start_of(snapshot.line_of(open)), start, open, close, kind });
            if ends_statement(snapshot, close) {
                regions.push(StructureRegion { header: start, start, open, close, kind: StructureKind::Statement });
            }
        }
        regions.extend(directive_regions(snapshot, &directives));
        regions.sort_unstable();
        regions
    }
}

/// Scans `snapshot`, returning the matched braces and parentheses with the kind of region each pair makes, and the
/// offsets of the `#` of every preprocessor directive.
fn scan(snapshot: &TextSnapshot) -> (Vec<(ByteOffset, ByteOffset, StructureKind)>, Vec<ByteOffset>) {
    let mut scanner = Scanner::default();
    let (mut open_braces, mut open_parentheses) = (Vec::new(), Vec::new());
    let (mut pairs, mut directives) = (Vec::new(), Vec::new());
    let mut offset = 0_usize;
    for chunk in snapshot.chunks() {
        for character in chunk.chars() {
            let at = ByteOffset::new(offset);
            match scanner.step(character) {
                Some('{') => open_braces.push(at),
                Some('(') => open_parentheses.push(at),
                Some('}') => pairs.extend(open_braces.pop().map(|open| (open, at, StructureKind::Block))),
                Some(')') => pairs.extend(open_parentheses.pop().map(|open| (open, at, StructureKind::List))),
                Some('#') => directives.push(ByteOffset::new(offset.saturating_sub(1))),
                _ => {}
            }
            offset = offset.saturating_add(character.len_utf8());
        }
    }
    (pairs, directives)
}

/// Returns the start of the header line of a block opening at `open`: the brace's own line, or the line before it
/// when the brace stands alone on its line after a declaration or statement.
fn header_of(snapshot: &TextSnapshot, open: ByteOffset) -> ByteOffset {
    let line = snapshot.line_of(open);
    let line_start = snapshot.line_start(line).unwrap_or_default();
    let is_alone = snapshot.text_in(line_start..open).is_ok_and(|before| before.trim().is_empty());
    let previous = line.get().checked_sub(1).map(LineIndex::new);
    let header = previous.filter(|previous_line| {
        is_alone && snapshot.line_text(*previous_line).is_some_and(|text| !text.trim().is_empty() && !text.trim_end().ends_with([';', '{', '}']))
    });
    header.and_then(|header_line| snapshot.line_start(header_line)).unwrap_or(line_start)
}

/// Returns the line where the statement or declaration holding `line` begins: `line`, or an earlier line that `line`
/// continues (EDITOR-021).
fn construct_start(snapshot: &TextSnapshot, line: LineIndex) -> LineIndex {
    let mut current = line;
    for _ in 0..MAXIMUM_CONTINUATION_LINES {
        let Some(previous) = current.get().checked_sub(1).map(LineIndex::new) else { break };
        let (Some(previous_text), Some(current_text)) = (snapshot.line_text(previous), snapshot.line_text(current)) else { break };
        if !continues(previous_text.trim(), current_text.trim()) {
            break;
        }
        current = previous;
    }
    current
}

/// Returns whether a line reading `current` goes on with the statement or declaration of the line above, reading
/// `previous`, both trimmed.
fn continues(previous: &str, current: &str) -> bool {
    if previous.is_empty() || previous.starts_with(['/', '*', '#', '[']) {
        return false;
    }
    CONTINUING_ENDINGS.iter().any(|ending| previous.ends_with(ending)) || CONTINUING_STARTS.iter().any(|start| current.starts_with(start))
}

/// Returns whether the parenthesis at `close` ends a statement: the next text after it, on its line or the next one,
/// is a `;` (EDITOR-088).
fn ends_statement(snapshot: &TextSnapshot, close: ByteOffset) -> bool {
    let close_line = snapshot.line_of(close);
    let after_close = ByteOffset::new(close.get().saturating_add(1));
    let rest = snapshot.line_end(close_line).and_then(|end| snapshot.text_in(after_close..end).ok());
    let rest_trimmed = rest.as_deref().map_or("", str::trim_start);
    if !rest_trimmed.is_empty() {
        return rest_trimmed.starts_with(';');
    }
    snapshot.line_text(LineIndex::new(close_line.get().saturating_add(1))).is_some_and(|next| next.trim_start().starts_with(';'))
}

/// Returns the preprocessor blocks the directives at `directives` make: each `#region` with its `#endregion`, and each
/// `#if` with its `#endif`. Directives without a match make no region (EDITOR-091).
fn directive_regions(snapshot: &TextSnapshot, directives: &[ByteOffset]) -> Vec<StructureRegion> {
    let (mut open_regions, mut open_conditions, mut regions) = (Vec::new(), Vec::new(), Vec::new());
    for hash in directives {
        let line = snapshot.line_of(*hash);
        let text = snapshot.line_text(line).unwrap_or_default();
        let keyword = text.trim_start().trim_start_matches('#').split(|character: char| !character.is_ascii_alphabetic()).next().unwrap_or_default();
        match keyword {
            "region" => open_regions.push(*hash),
            "if" => open_conditions.push(*hash),
            "endregion" => close_directive(&mut open_regions, *hash, snapshot, &mut regions),
            "endif" => close_directive(&mut open_conditions, *hash, snapshot, &mut regions),
            _ => {}
        }
    }
    regions
}

/// Closes the innermost directive open in `open` with the directive at `close`, adding the block they make to
/// `regions`.
fn close_directive(open: &mut Vec<ByteOffset>, close: ByteOffset, snapshot: &TextSnapshot, regions: &mut Vec<StructureRegion>) {
    if let Some(opening) = open.pop() {
        let header = snapshot.line_start(snapshot.line_of(opening)).unwrap_or_default();
        regions.push(StructureRegion { header, start: header, open: opening, close, kind: StructureKind::Directive });
    }
}

/// Where the scan is: in code, or inside something whose braces do not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ScanState {
    /// In code.
    #[default]
    Code,
    /// After a `/` in code.
    Slash,
    /// In a comment to the end of the line.
    LineComment,
    /// In a block comment.
    BlockComment,
    /// After a `*` in a block comment.
    BlockCommentStar,
    /// In a string with backslash escapes.
    String,
    /// After a backslash in a string.
    StringEscape,
    /// In a C# verbatim string, where `""` is a quote.
    VerbatimString,
    /// After a quote in a verbatim string: the string ends unless another quote follows.
    VerbatimStringQuote,
    /// After a `'`: a character literal or, in Rust, a lifetime.
    Apostrophe,
    /// Inside a character literal.
    CharacterLiteral,
    /// After a backslash in a character literal.
    CharacterEscape,
    /// After a `#` that starts a line: a preprocessor directive if a letter follows.
    Hash,
    /// In a preprocessor directive, to the end of the line.
    Directive,
}

/// A scan of text written with braces, character by character, that tells code from comments, strings, character
/// literals and preprocessor directives: the brace structure provider and the brace indentation provider read braces
/// through it.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Scanner {
    /// Where the scan is.
    state: ScanState,
    /// The previous character in code, which tells a verbatim string from a plain one.
    previous: Option<char>,
    /// Whether the current line has anything but spaces and tabs so far, which tells a directive's `#` from others.
    has_text_on_line: bool,
}

impl Scanner {
    /// Moves past `character`, returning it when it is a brace or parenthesis in code, or returning `#` when
    /// `character` shows that the `#` before it starts a preprocessor directive.
    pub(crate) fn step(&mut self, character: char) -> Option<char> {
        match self.step_directive(character) {
            DirectiveStep::Started => return Some('#'),
            DirectiveStep::Consumed => return None,
            DirectiveStep::Other => {}
        }
        let state = self.state;
        self.state = match (state, character) {
            (ScanState::Code | ScanState::Slash, '{' | '}' | '(' | ')') => {
                self.previous = Some(character);
                self.state = ScanState::Code;
                return Some(character);
            }
            (ScanState::Code, '/') => ScanState::Slash,
            (ScanState::Code, '"') if self.previous == Some('@') => ScanState::VerbatimString,
            (ScanState::Code | ScanState::Slash, '"') => ScanState::String,
            (ScanState::Code | ScanState::Slash, '\'') => ScanState::Apostrophe,
            (ScanState::Slash, '/') => ScanState::LineComment,
            (ScanState::Slash, '*') => ScanState::BlockComment,
            (ScanState::BlockComment | ScanState::BlockCommentStar, '*') => ScanState::BlockCommentStar,
            (ScanState::String, '\\') => ScanState::StringEscape,
            (ScanState::VerbatimString, '"') => ScanState::VerbatimStringQuote,
            (ScanState::Apostrophe, '\\') => ScanState::CharacterEscape,
            (ScanState::VerbatimString, _) | (ScanState::VerbatimStringQuote, '"') => ScanState::VerbatimString,
            (ScanState::Code | ScanState::Slash | ScanState::VerbatimStringQuote | ScanState::CharacterLiteral | ScanState::Hash | ScanState::Directive, _)
            | (ScanState::LineComment, '\n')
            | (ScanState::BlockCommentStar, '/')
            | (ScanState::String, '"' | '\n')
            | (ScanState::Apostrophe, '\n' | '\'') => ScanState::Code,
            (ScanState::LineComment, _) => ScanState::LineComment,
            (ScanState::BlockComment | ScanState::BlockCommentStar, _) => ScanState::BlockComment,
            (ScanState::String | ScanState::StringEscape, _) => ScanState::String,
            (ScanState::Apostrophe | ScanState::CharacterEscape, _) => ScanState::CharacterLiteral,
        };
        if state == ScanState::CharacterLiteral && character != '\'' {
            // A second character after the apostrophe that is not a closing quote: it was a lifetime, so this
            // character is code.
            self.state = ScanState::Code;
            return self.step(character);
        }
        if self.state == ScanState::Code || self.state == ScanState::Slash {
            self.previous = Some(character);
        }
        None
    }

    /// Returns whether the scan is inside a block comment.
    pub(crate) const fn is_in_block_comment(self) -> bool {
        matches!(self.state, ScanState::BlockComment | ScanState::BlockCommentStar)
    }

    /// Returns whether the scan is in code: outside comments, strings, character literals and directives.
    pub(crate) const fn is_in_code(self) -> bool {
        matches!(self.state, ScanState::Code | ScanState::Slash)
    }
}

impl Scanner {
    /// Moves past `character` where preprocessor directives are concerned, saying whether it started or belongs to a
    /// directive, or the ordinary scan must handle it.
    fn step_directive(&mut self, character: char) -> DirectiveStep {
        let had_text_on_line = self.has_text_on_line;
        self.has_text_on_line = character != '\n' && (had_text_on_line || !matches!(character, ' ' | '\t'));
        match self.state {
            ScanState::Hash => {
                if character.is_ascii_alphabetic() {
                    self.state = ScanState::Directive;
                    return DirectiveStep::Started;
                }
                self.state = ScanState::Code;
                DirectiveStep::Other
            }
            ScanState::Directive => {
                if character == '\n' {
                    self.state = ScanState::Code;
                }
                DirectiveStep::Consumed
            }
            ScanState::Code if character == '#' && !had_text_on_line => {
                self.state = ScanState::Hash;
                DirectiveStep::Consumed
            }
            ScanState::Code
            | ScanState::Slash
            | ScanState::LineComment
            | ScanState::BlockComment
            | ScanState::BlockCommentStar
            | ScanState::String
            | ScanState::StringEscape
            | ScanState::VerbatimString
            | ScanState::VerbatimStringQuote
            | ScanState::Apostrophe
            | ScanState::CharacterLiteral
            | ScanState::CharacterEscape => DirectiveStep::Other,
        }
    }
}

/// What a character means for preprocessor directives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirectiveStep {
    /// The character shows that the `#` before it starts a directive.
    Started,
    /// The character is part of a directive, or a `#` that may start one.
    Consumed,
    /// The character is for the ordinary scan.
    Other,
}

#[cfg(test)]
#[path = "../tests/unit/brace_structure_provider.rs"]
mod tests;
