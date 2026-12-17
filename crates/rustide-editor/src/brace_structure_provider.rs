//! The [`BraceStructureProvider`] type.

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{StructureKind, StructureProvider, StructureRegion};

/// Finds regions by matching braces and parentheses, outside comments, strings and character literals, for languages
/// written with braces (C#, Rust, C, C++ and others) until a language service gives exact regions. Braces make
/// blocks and parentheses make lists. When a brace opens a line on its own, the line before it is the header, so a
/// declaration keeps its glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BraceStructureProvider;

impl StructureProvider for BraceStructureProvider {
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        let mut scanner = Scanner::default();
        let (mut open_braces, mut open_parentheses) = (Vec::new(), Vec::new());
        let mut pairs = Vec::new();
        let mut offset = 0_usize;
        for chunk in snapshot.chunks() {
            for character in chunk.chars() {
                let at = ByteOffset::new(offset);
                match scanner.step(character) {
                    Some('{') => open_braces.push(at),
                    Some('(') => open_parentheses.push(at),
                    Some('}') => pairs.extend(open_braces.pop().map(|open| (open, at, StructureKind::Block))),
                    Some(')') => pairs.extend(open_parentheses.pop().map(|open| (open, at, StructureKind::List))),
                    _ => {}
                }
                offset = offset.saturating_add(character.len_utf8());
            }
        }
        let mut regions: Vec<StructureRegion> = pairs
            .into_iter()
            .filter(|(open, close, _)| snapshot.line_of(*open) < snapshot.line_of(*close))
            .map(|(open, close, kind)| StructureRegion { header: header_of(snapshot, open, kind), open, close, kind })
            .collect();
        regions.sort_unstable();
        regions
    }
}

/// Returns the start of the header line of a construct of `kind` opening at `open`.
fn header_of(snapshot: &TextSnapshot, open: ByteOffset, kind: StructureKind) -> ByteOffset {
    let line = snapshot.line_of(open);
    let line_start = snapshot.line_start(line).unwrap_or_default();
    if kind == StructureKind::List {
        return line_start;
    }
    let is_alone = snapshot.text_in(line_start..open).is_ok_and(|before| before.trim().is_empty());
    let previous = line.get().checked_sub(1).map(LineIndex::new);
    let header = previous.filter(|previous_line| {
        is_alone && snapshot.line_text(*previous_line).is_some_and(|text| !text.trim().is_empty() && !text.trim_end().ends_with([';', '{', '}']))
    });
    header.and_then(|header_line| snapshot.line_start(header_line)).unwrap_or(line_start)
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
}

/// The scanner's state and the character before.
#[derive(Debug, Clone, Copy, Default)]
struct Scanner {
    /// Where the scan is.
    state: ScanState,
    /// The previous character in code, which tells a verbatim string from a plain one.
    previous: Option<char>,
}

impl Scanner {
    /// Moves past `character`, returning it when it is a brace or parenthesis in code.
    fn step(&mut self, character: char) -> Option<char> {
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
            (ScanState::Code | ScanState::Slash | ScanState::VerbatimStringQuote | ScanState::CharacterLiteral, _)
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
}

#[cfg(test)]
#[path = "../tests/unit/brace_structure_provider.rs"]
mod tests;
