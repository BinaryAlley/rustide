//! The [`single_line`] function.

use gpui::SharedString;

/// The most characters of a text that are laid out. No window is wide enough for more, and the work for a text grows with its length.
const MOST_CHARACTERS: usize = 1_000;

/// What stands at the end of a text that was cut off.
pub(crate) const CUT_OFF_MARK: &str = "...";

/// The most characters of a line that one can scroll to: more than the part of a line that a search keeps, with the path before it.
const MOST_CHARACTERS_TO_THE_SIDE: usize = 20_000;

/// Returns `text` as a list shows it in a row of one line: every line break is a space (ERRORLIST-004), and what is far too long for any window is cut off here
/// already, so that a text of a megabyte is as quick to draw as any other.
pub fn single_line(text: &str) -> SharedString {
    first_characters(text, MOST_CHARACTERS)
}

/// Returns `text` in one line as [`single_line`] does, but with as much of it as a list shows that scrolls to the side.
pub(crate) fn long_line(text: &str) -> SharedString {
    first_characters(text, MOST_CHARACTERS_TO_THE_SIDE)
}

/// Returns `text` in one line with at most `count` characters of it.
fn first_characters(text: &str, count: usize) -> SharedString {
    let mut line = String::with_capacity(text.len().min(count));
    let mut characters = text.chars().peekable();
    for _ in 0..count {
        match characters.next() {
            None => return line.into(),
            Some('\r') => {
                characters.next_if_eq(&'\n');
                line.push(' ');
            }
            Some('\n' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}') => line.push(' '),
            Some(character) => line.push(character),
        }
    }
    if characters.peek().is_some() {
        line.push_str(CUT_OFF_MARK);
    }
    line.into()
}

#[cfg(test)]
#[path = "../tests/unit/single_line.rs"]
mod tests;
