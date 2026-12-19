//! The [`single_line`] function.

use gpui::SharedString;

/// The most characters of a text that are laid out. No window is wide enough for more, and the work for a text grows with its length.
const MOST_CHARACTERS: usize = 1_000;

/// What stands at the end of a text that was cut off.
pub(crate) const CUT_OFF_MARK: &str = "...";

/// Returns `text` as a list shows it in a row of one line: every line break is a space (ERRORLIST-004), and what is far too long for any window is cut off here
/// already, so that a text of a megabyte is as quick to draw as any other.
pub fn single_line(text: &str) -> SharedString {
    let mut line = String::with_capacity(text.len().min(MOST_CHARACTERS));
    let mut characters = text.chars().peekable();
    for _ in 0..MOST_CHARACTERS {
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
