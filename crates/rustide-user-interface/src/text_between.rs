//! The [`text_between`] function.

use rustide_text::LineEnding;

use crate::{OutputPlace, TextLines};

/// Returns the text of `lines` from `start` to `end`, with the line breaks of the platform, for the clipboard.
pub fn text_between(lines: &impl TextLines, start: OutputPlace, end: OutputPlace) -> String {
    text_between_told(lines, start, end, |_| None)
}

/// Does what [`text_between`] does for somebody who may not read every line: what `withheld` returns for the index of a line stands in the place of what is
/// selected of it (OUTPUT-063).
pub(crate) fn text_between_told(lines: &impl TextLines, start: OutputPlace, end: OutputPlace, withheld: impl Fn(usize) -> Option<String>) -> String {
    let mut text = String::new();
    for index in start.line..=end.line {
        if index > start.line {
            text.push_str(LineEnding::of_system().as_str());
        }
        if let Some(words) = withheld(index) {
            text.push_str(&words);
            continue;
        }
        let line = lines.line_text(index).unwrap_or_default();
        let from = if index == start.line { start.offset } else { 0 };
        let to = if index == end.line { end.offset } else { line.len() };
        text.push_str(line.get(from..to).unwrap_or_default());
    }
    text
}

#[cfg(test)]
#[path = "../tests/unit/text_between.rs"]
mod tests;
