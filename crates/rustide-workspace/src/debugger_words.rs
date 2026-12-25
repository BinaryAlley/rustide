//! The words of a debugger in what Rustide tells the user (DEBUGRUN-083).

/// The most characters of a debugger's words that are told in one line.
const MAXIMUM_LENGTH: usize = 4_096;

/// Returns `words`, which another program chose, as part of one short line: every line break, of which a carriage return with a line feed is one, and every
/// other control character is a space, and what is behind the first 4,096 characters is cut off.
///
/// Every word of a debugger that is told in one line goes through this once, where it enters the session or, when it is no more than a word in a sentence of
/// Rustide, where that sentence is made. What a program wrote and the message of an exception keep their lines.
pub fn in_one_line(words: &str) -> String {
    characters_in_one_line(words).take(MAXIMUM_LENGTH).collect()
}

/// Returns the characters of `words` as [`in_one_line`] tells them, but all of them: for what a program holds, which a person can copy whole. They are made one
/// by one, so that whoever shows the start of a long text looks at no more than that.
pub fn characters_in_one_line(words: &str) -> impl Iterator<Item = char> {
    let mut is_behind_carriage_return = false;
    words.chars().filter_map(move |character| {
        let is_rest_of_line_break = is_behind_carriage_return && character == '\n';
        is_behind_carriage_return = character == '\r';
        let is_shown = !character.is_control() && !matches!(character, '\u{2028}' | '\u{2029}');
        (!is_rest_of_line_break).then_some(if is_shown { character } else { ' ' })
    })
}

#[cfg(test)]
#[path = "../tests/unit/debugger_words.rs"]
mod tests;
