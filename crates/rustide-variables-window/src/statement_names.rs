//! The names that stand in the statement at which a program is paused, which decide what Autos lists (VARIABLES-064).

use std::{collections::HashSet, ops::Range};

use rustide_text::{ByteOffset, TextSnapshot};

/// Returns the names in the statement of `text` that `offset` is in and in the one before it. `places` are those at which a program can pause, in their order;
/// the braces of a block among them are no statements here.
pub(crate) fn names_of_statements(text: &TextSnapshot, places: &[Range<ByteOffset>], offset: ByteOffset) -> HashSet<String> {
    let code_of = |place: &Range<ByteOffset>| text.text_in(place.clone()).unwrap_or_default();
    let begun = places.partition_point(|place| place.start <= offset);
    let Some((current, before)) = places.get(..begun).and_then(<[_]>::split_last) else { return HashSet::new() };
    let mut names = names_in(&code_of(current));
    let previous = before.iter().rev().map(code_of).find(|code| !matches!(code.as_ref(), "{" | "}"));
    names.extend(previous.map_or_default(|code| names_in(&code)));
    names
}

/// Returns the words in `code` that can be the names of variables: neither numbers nor what stands behind a dot, which is the name of a member. Words of the
/// language and those in texts are among them; what is no variable is looked for in vain.
pub(crate) fn names_in(code: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    // The last character before the word that is not white space, and the one before that.
    let (mut last, mut last_but_one) = (' ', ' ');
    let mut rest = code;
    while let Some(first) = rest.chars().next() {
        let is_in_word = |character: char| character.is_alphanumeric() || character == '_';
        let end = if is_in_word(first) { rest.find(|character| !is_in_word(character)).unwrap_or(rest.len()) } else { first.len_utf8() };
        let (piece, behind) = rest.split_at(end);
        // Two dots are those of a range, behind which stands a variable.
        let is_member = last == '.' && last_but_one != '.';
        if is_in_word(first) && !first.is_numeric() && !is_member {
            names.insert(piece.to_owned());
        }
        if !first.is_whitespace() {
            (last_but_one, last) = (last, first);
        }
        rest = behind;
    }
    names
}

#[cfg(test)]
#[path = "../tests/unit/statement_names.rs"]
mod tests;
