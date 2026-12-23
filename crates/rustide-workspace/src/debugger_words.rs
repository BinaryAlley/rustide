//! The words of a debugger in what Rustide tells the user (DEBUGRUN-083).

/// The most characters of a debugger's words that the reason of a failed session holds.
const MAXIMUM_LENGTH: usize = 4_096;

/// Returns `words`, which another program chose, as part of one short line: every line break, of which a carriage return with a line feed is one, and every
/// other control character is a space, and what is behind the first 4,096 characters is cut off.
pub(crate) fn in_one_line(words: &str) -> String {
    let is_shown = |character: char| !character.is_control() && !matches!(character, '\u{2028}' | '\u{2029}');
    words.replace("\r\n", "\n").chars().map(|character| if is_shown(character) { character } else { ' ' }).take(MAXIMUM_LENGTH).collect()
}

#[cfg(test)]
#[path = "../tests/unit/debugger_words.rs"]
mod tests;
