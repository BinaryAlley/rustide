//! Showing a text of several lines that another program wrote, such as why a project could not be loaded (SETREE-042).

use gpui::SharedString;
use rustide_text::disguises;

use crate::asked_question::REPLACEMENT;

/// The most lines that are shown.
const MOST_LINES: usize = 20;

/// The most characters of a line that are shown.
const MOST_CHARACTERS_IN_A_LINE: usize = 160;

/// What stands where something was left out.
const CUT_MARK: &str = "...";

/// Returns what to show of `text`, which comes from outside of Rustide: its lines without the empty ones, not more and not longer than a tooltip can hold,
/// with "..." where something was left out. A tab becomes a space, and a character that could disguise the text the replacement character. Returns `None`
/// when no line says anything.
pub fn outside_text(text: &str) -> Option<SharedString> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let mut shown = String::new();
    for line in lines.by_ref().take(MOST_LINES) {
        if !shown.is_empty() {
            shown.push('\n');
        }
        push_line(&mut shown, line);
    }
    if shown.is_empty() {
        return None;
    }
    if lines.next().is_some() {
        shown.push('\n');
        shown.push_str(CUT_MARK);
    }
    Some(shown.into())
}

/// Appends what to show of `line` to `shown`.
fn push_line(shown: &mut String, line: &str) {
    let mut characters = line.chars();
    for character in characters.by_ref().take(MOST_CHARACTERS_IN_A_LINE) {
        match character {
            '\t' => shown.push(' '),
            disguising if disguises(disguising) => shown.push_str(REPLACEMENT),
            _ => shown.push(character),
        }
    }
    if characters.next().is_some() {
        shown.push_str(CUT_MARK);
    }
}

#[cfg(test)]
#[path = "../tests/unit/outside_text.rs"]
mod tests;
