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
    first_characters([text], MOST_CHARACTERS, |_| {})
}

/// Returns `text` in one line as [`single_line`] does, but with as much of it as a list shows that scrolls to the side.
pub(crate) fn long_line(text: &str) -> SharedString {
    first_characters([text], MOST_CHARACTERS_TO_THE_SIDE, |_| {})
}

/// Returns `parts` one after the other in one line, as [`single_line`] shows a text, and tells `part_ends_at` where in that line each part ends, in bytes
/// and in the order of the parts. A part that begins behind the place where the line is cut off is not told.
pub(crate) fn single_line_of_parts<'part>(parts: impl IntoIterator<Item = &'part str, IntoIter: Clone>, part_ends_at: impl FnMut(usize)) -> SharedString {
    first_characters(parts, MOST_CHARACTERS, part_ends_at)
}

/// Returns `parts` joined in one line with at most `count` characters of them, telling `part_ends_at` where in the line each part ends.
fn first_characters<'part>(parts: impl IntoIterator<Item = &'part str, IntoIter: Clone>, count: usize, mut part_ends_at: impl FnMut(usize)) -> SharedString {
    let parts = parts.into_iter();
    let mut line = String::with_capacity(parts.clone().map(str::len).sum::<usize>().min(count));
    let (mut characters_left, mut is_behind_carriage_return) = (count, false);
    for part in parts {
        for character in part.chars() {
            // A carriage return and the line feed behind it are one line break, also when they are in two parts.
            let is_rest_of_line_break = is_behind_carriage_return && character == '\n';
            is_behind_carriage_return = character == '\r';
            if is_rest_of_line_break {
                continue;
            }
            if characters_left == 0 {
                part_ends_at(line.len());
                line.push_str(CUT_OFF_MARK);
                return line.into();
            }
            characters_left = characters_left.saturating_sub(1);
            line.push(if matches!(character, '\r' | '\n' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}') { ' ' } else { character });
        }
        part_ends_at(line.len());
    }
    line.into()
}

#[cfg(test)]
#[path = "../tests/unit/single_line.rs"]
mod tests;
