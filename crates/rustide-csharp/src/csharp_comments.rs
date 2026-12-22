//! The lines of the comments of a C# text (TASKLIST-011).

use std::ops::Range;

use rustide_syntax::parse_text;
use rustide_text::{ByteOffset, TextSnapshot};

use crate::csharp_syntax_extension::CSharpSyntaxExtension;

/// The mark that begins a comment up to the end of its line. More slashes behind it belong to it, as in a documentation comment.
const LINE_MARK: &str = "//";

/// The mark that begins a comment that can go over several lines.
const BLOCK_START: &str = "/*";

/// The mark that ends such a comment.
const BLOCK_END: &str = "*/";

/// Returns the lines of the comments of `snapshot` in the order of the text: what each comment says on each of its lines, without its marks, without the stars
/// that begin a line of a comment over several lines, and without the white space around it. A line that says nothing is left out, and code that the
/// compiler leaves out has no comments, as it has none of their colors. Returns `None` when the text cannot be parsed. It parses the whole text, so it runs on
/// a background thread.
pub(crate) fn comment_lines(snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
    let tree = parse_text(tree_sitter_c_sharp::LANGUAGE, &CSharpSyntaxExtension, snapshot)?;
    let mut lines = Vec::new();
    // A comment can stand anywhere, so every node is looked at, one after the other: a text can be nested deeper than the stack allows.
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        let is_comment = matches!(node.kind(), "comment" | "documentation_comment");
        if is_comment {
            add_lines(snapshot, node.start_byte()..node.end_byte(), &mut lines);
        }
        if !is_comment && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return Some(lines);
            }
        }
    }
}

/// Adds the lines of the comment at the bytes `range` of `snapshot` to `lines`. A documentation comment is one comment for all its lines, each with its own
/// slashes.
fn add_lines(snapshot: &TextSnapshot, range: Range<usize>, lines: &mut Vec<Range<ByteOffset>>) {
    let Ok(text) = snapshot.text_in(ByteOffset::new(range.start)..ByteOffset::new(range.end)) else { return };
    let block = text.strip_prefix(BLOCK_START).map(|rest| rest.strip_suffix(BLOCK_END).unwrap_or(rest));
    let said = block.unwrap_or(&text);
    let mut line_start = range.start.saturating_add(if block.is_some() { BLOCK_START.len() } else { 0 });
    for line in said.split('\n') {
        let begun = line.trim_start();
        let behind_marks = match block {
            Some(_) => Some(begun.trim_start_matches('*')),
            None => begun.strip_prefix(LINE_MARK).map(|rest| rest.trim_start_matches('/')),
        };
        if let Some(shown_from) = behind_marks.map(str::trim_start) {
            let shown = shown_from.trim_end();
            if !shown.is_empty() {
                let start = line_start.saturating_add(line.len().saturating_sub(shown_from.len()));
                lines.push(ByteOffset::new(start)..ByteOffset::new(start.saturating_add(shown.len())));
            }
        }
        line_start = line_start.saturating_add(line.len()).saturating_add(1);
    }
}
#[cfg(test)]
#[path = "../tests/unit/csharp_comments.rs"]
mod tests;
