//! The [`text_between`] function.

use rustide_text::LineEnding;

use crate::{OutputPlace, TextLines};

/// Returns the text of `lines` from `start` to `end`, with the line breaks of the platform, for the clipboard.
pub fn text_between(lines: &impl TextLines, start: OutputPlace, end: OutputPlace) -> String {
    let mut text = String::new();
    for index in start.line..=end.line {
        let line = lines.line_text(index).unwrap_or_default();
        let from = if index == start.line { start.offset } else { 0 };
        let to = if index == end.line { end.offset } else { line.len() };
        if index > start.line {
            text.push_str(LineEnding::of_system().as_str());
        }
        text.push_str(line.get(from..to).unwrap_or_default());
    }
    text
}

#[cfg(test)]
#[path = "../tests/unit/text_between.rs"]
mod tests;
