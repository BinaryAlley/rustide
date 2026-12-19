//! The [`BraceIndentationProvider`] type.

use rustide_text::{LineIndex, TextSnapshot};

use crate::{
    EditorSettings, IndentationProvider,
    brace_structure_provider::Scanner,
    indentation_provider::{MAXIMUM_BYTES_READ_BACK, block_indentation, line_indentation},
};

/// Gives the indentation of the block rule of EDITOR-129, for languages written with braces (C#, Rust, C, C++ and
/// others): a line inside a block is one level deeper than the line holding the innermost unclosed `{` above it, a
/// line starting with `}` is indented like the line holding its `{`, and a line outside every block is at the left
/// edge. A language may add section labels, such as C#'s `case` and `default`: a line in a section is one level deeper
/// than its label.
///
/// It reads the text back from the line, line by line, skipping `//` and `/* */` comments, strings and character
/// literals, until it finds the enclosing `{`, so its cost follows the distance to that brace, not the file's size.
/// After [`MAXIMUM_BYTES_READ_BACK`] bytes it stops and gives the indentation of the nearest line above with text
/// instead. Approximations: verbatim and raw strings are taken to end with their line; whether a line starts inside a
/// block comment is told from the nearest `/*` or stray `*/` above it, so a brace inside a block comment that is still
/// open at the line counts as code; preprocessor branches count as if all were active.
#[derive(Debug, Clone, Copy, Default)]
pub struct BraceIndentationProvider {
    /// Returns whether a line, without its leading white space, is a section label.
    is_section_label: Option<fn(&str) -> bool>,
}

impl BraceIndentationProvider {
    /// Creates a provider that also indents the lines of a section one level deeper than its label: a line starting,
    /// after white space, with text for which `is_section_label` returns `true`, at the level of the line asked about.
    /// The label's own line, a line starting with `}`, and a line inside a block opened after the label follow the block
    /// rule.
    pub const fn with_section_labels(is_section_label: fn(&str) -> bool) -> Self {
        Self { is_section_label: Some(is_section_label) }
    }
}

impl IndentationProvider for BraceIndentationProvider {
    fn indentation(&self, snapshot: &TextSnapshot, line: LineIndex, settings: &EditorSettings) -> usize {
        let text = snapshot.line_text(line).unwrap_or_default();
        let first_text = text.trim_start_matches([' ', '\t']);
        let starts_with_closer = first_text.starts_with('}');
        let is_section_label = self.is_section_label.filter(|_| !starts_with_closer && !self.is_label(first_text));
        let found = enclosing_construct(snapshot, line, is_section_label);
        let level = settings.indent_size;
        match found.construct {
            Construct::Block(brace_line) if starts_with_closer && !found.starts_in_comment => line_indentation(snapshot, brace_line, settings),
            Construct::Block(opening_line) | Construct::Section(opening_line) => line_indentation(snapshot, opening_line, settings).saturating_add(level),
            Construct::Outside => 0,
            Construct::Unknown => block_indentation(snapshot, line, settings),
        }
    }
}

impl BraceIndentationProvider {
    /// Returns whether `text`, a line without its leading white space, is a section label.
    fn is_label(self, text: &str) -> bool {
        self.is_section_label.is_some_and(|is_section_label| is_section_label(text))
    }
}

/// What encloses a line, as read back from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Construct {
    /// A block whose `{` is on this line.
    Block(LineIndex),
    /// A section whose label is this line.
    Section(LineIndex),
    /// Nothing: the line is outside every block.
    Outside,
    /// Not found within the bytes the reading may take.
    Unknown,
}

/// What reading back from a line found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Enclosing {
    /// The construct around the line.
    construct: Construct,
    /// Whether the line starts inside a block comment, so its leading `}` does not count.
    starts_in_comment: bool,
}

/// Reads back from `line` to the construct that encloses it: the innermost unclosed `{` above it or, with
/// `is_section_label`, a section label at the line's own level, whichever comes first.
fn enclosing_construct(snapshot: &TextSnapshot, line: LineIndex, is_section_label: Option<fn(&str) -> bool>) -> Enclosing {
    let mut depth = 0_usize;
    let mut is_in_comment_above = false;
    let mut starts_in_comment = false;
    let mut bytes_read = 0_usize;
    let mut braces = Vec::new();
    let indexes = (0..line.get().min(snapshot.line_count())).rev().map(LineIndex::new);
    for (index, text) in indexes.zip(snapshot.line_texts_above(line)) {
        bytes_read = bytes_read.saturating_add(text.len()).saturating_add(1);
        if bytes_read > MAXIMUM_BYTES_READ_BACK {
            return Enclosing { construct: Construct::Unknown, starts_in_comment };
        }
        braces.clear();
        // Most lines have nothing the scan looks for, and passing them over keeps Enter fast between the members of a very large class.
        let has_marks = text.bytes().any(|byte| matches!(byte, b'{' | b'}' | b'*'));
        let comments = if has_marks { scan_line(&text, &mut braces) } else { LineComments::default() };
        let mut code = 0..text.len();
        if is_in_comment_above {
            // This line is inside a comment that ends further down, unless it opens it.
            let Some(opening) = comments.open_comment_start else { continue };
            code.end = opening;
            is_in_comment_above = false;
        } else if let Some(opening) = comments.open_comment_start {
            // A comment opened here is still open at `line`: whatever was read below it is comment.
            depth = 0;
            starts_in_comment = true;
            code.end = opening;
        }
        if let Some(closing_end) = comments.stray_comment_end {
            code.start = closing_end;
            is_in_comment_above = true;
        }
        for (_, brace) in braces.iter().rev().filter(|(position, _)| code.contains(position)) {
            if *brace == '}' {
                depth = depth.saturating_add(1);
            } else if depth == 0 {
                return Enclosing { construct: Construct::Block(index), starts_in_comment };
            } else {
                depth = depth.saturating_sub(1);
            }
        }
        let is_label = || is_section_label.is_some_and(|is_section_label| is_section_label(text.trim_start_matches([' ', '\t'])));
        if depth == 0 && code.start == 0 && is_label() {
            return Enclosing { construct: Construct::Section(index), starts_in_comment };
        }
    }
    Enclosing { construct: Construct::Outside, starts_in_comment }
}

/// Where block comments start and end on one line, scanned as if it started in code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct LineComments {
    /// Where the line's code starts again after a `*/` that closes a comment opened on an earlier line.
    stray_comment_end: Option<usize>,
    /// Where a comment that is still open at the end of the line starts.
    open_comment_start: Option<usize>,
}

/// Scans `text`, one line, as if it started in code: puts its braces in code into `braces`, with their byte positions,
/// and returns where block comments cross its ends.
fn scan_line(text: &str, braces: &mut Vec<(usize, char)>) -> LineComments {
    let mut scanner = Scanner::default();
    let mut comments = LineComments::default();
    let mut characters = text.char_indices().peekable();
    while let Some((position, character)) = characters.next() {
        let is_comment_end = character == '*' && characters.peek().is_some_and(|(_, next)| *next == '/');
        if is_comment_end && scanner.is_in_code() && comments.stray_comment_end.is_none() {
            comments.stray_comment_end = Some(position.saturating_add(2));
            braces.clear();
            characters.next();
            continue;
        }
        let was_in_comment = scanner.is_in_block_comment();
        let found = scanner.step(character);
        if !was_in_comment && scanner.is_in_block_comment() {
            comments.open_comment_start = Some(position.saturating_sub(1));
        } else if was_in_comment && !scanner.is_in_block_comment() {
            comments.open_comment_start = None;
        }
        if let Some(brace @ ('{' | '}')) = found {
            braces.push((position, brace));
        }
    }
    comments
}

#[cfg(test)]
#[path = "../tests/unit/brace_indentation_provider.rs"]
mod tests;
