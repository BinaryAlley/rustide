//! What the details of an entry of the Error List say: its whole description on as many lines as it needs (ERRORLIST-029).

use crate::single_line::CUT_OFF_MARK;

/// The most characters on one line. A description that is longer goes on in the next one.
const LINE_LENGTH: usize = 120;

/// The most characters of a description that are shown, as in a tooltip (ERRORLIST-028).
const MOST_CHARACTERS: usize = 10_000;

/// Returns whether the details of an entry that says `description` have more to show than its row: several lines, or one that is longer than a line of them.
/// Of a long text this looks at the beginning only, since it is asked for every row that is drawn.
pub(crate) fn has_details(description: &str) -> bool {
    let text = description.trim_end();
    text.chars().take(LINE_LENGTH).any(is_line_break) || text.chars().nth(LINE_LENGTH).is_some()
}

/// Returns the lines of the details of an entry that says `description`, or none when they have nothing more to show than its row. A line that is too long goes
/// on behind a space, or anywhere when it has none.
pub(crate) fn detail_lines(description: &str) -> Vec<String> {
    if !has_details(description) {
        return Vec::new();
    }
    let text = description.trim_end();
    let mut shown: String = text.chars().take(MOST_CHARACTERS).collect();
    if shown.len() < text.len() {
        shown.push_str(CUT_OFF_MARK);
    }
    shown.replace("\r\n", "\n").split(is_line_break).flat_map(broken_into_lines).collect()
}

/// Returns whether `character` ends a line.
const fn is_line_break(character: char) -> bool {
    matches!(character, '\n' | '\r')
}

/// Returns `line` in parts that are short enough, at least one.
fn broken_into_lines(line: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = line.trim_end();
    while let Some((longest, _)) = rest.char_indices().nth(LINE_LENGTH) {
        // The spaces at the beginning of a line are no place to break it: nothing would stand before them.
        let text_start = rest.len().saturating_sub(rest.trim_start().len());
        let spaces =
            rest.char_indices().take_while(|(index, _)| *index <= longest).filter(|(index, character)| *index > text_start && character.is_whitespace());
        let end = spaces.last().map_or(longest, |(index, _)| index);
        let Some((part, further)) = rest.split_at_checked(end) else { break };
        parts.push(part.trim_end().to_owned());
        rest = further.trim_start();
    }
    parts.push(rest.to_owned());
    parts
}

#[cfg(test)]
#[path = "../tests/unit/error_details.rs"]
mod tests;
