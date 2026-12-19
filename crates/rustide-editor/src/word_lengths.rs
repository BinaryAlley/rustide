//! How far the words around a place in a text reach, for moving and selecting by word.

/// What kind of character a character is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CharacterClass {
    /// Letters, digits and underscores.
    Word,
    /// Spaces and tabs.
    Space,
    /// Line breaks.
    LineBreak,
    /// Everything else.
    Punctuation,
}

/// Returns the class of `character`.
pub(crate) fn class_of(character: char) -> CharacterClass {
    match character {
        '\n' | '\r' => CharacterClass::LineBreak,
        space if space.is_whitespace() => CharacterClass::Space,
        letter if letter.is_alphanumeric() || letter == '_' => CharacterClass::Word,
        _ => CharacterClass::Punctuation,
    }
}

/// Returns the bytes of `after`, the characters after a place, up to the start of the next word on the line: the rest of the word or punctuation run, then
/// spaces.
pub fn word_length_after(after: impl Iterator<Item = char>) -> usize {
    let mut characters = after.peekable();
    let run_class = characters.peek().map(|first| class_of(*first)).filter(|class| *class != CharacterClass::Space && *class != CharacterClass::LineBreak);
    let mut length = 0_usize;
    while let Some(character) = characters.next_if(|next| Some(class_of(*next)) == run_class) {
        length = length.saturating_add(character.len_utf8());
    }
    while let Some(character) = characters.next_if(|next| class_of(*next) == CharacterClass::Space) {
        length = length.saturating_add(character.len_utf8());
    }
    length
}

/// Returns the bytes of `before`, the characters before a place from the nearest one on, back to the start of the word before it on the line: spaces, then the
/// word or punctuation run.
pub fn word_length_before(before: impl Iterator<Item = char>) -> usize {
    let mut characters = before.peekable();
    let mut length = 0_usize;
    while let Some(character) = characters.next_if(|next| class_of(*next) == CharacterClass::Space) {
        length = length.saturating_add(character.len_utf8());
    }
    let run_class = characters.peek().map(|first| class_of(*first)).filter(|class| *class != CharacterClass::LineBreak);
    while let Some(character) = characters.next_if(|next| Some(class_of(*next)) == run_class) {
        length = length.saturating_add(character.len_utf8());
    }
    length
}

/// Returns the bytes before and after a place that belong to the run of word, punctuation or space characters around it on its line, as double-clicking
/// selects. `before` are the characters before the place, from the nearest one on, and `after` those after it. At the end of a line it is the run before the
/// place.
pub fn word_lengths_around(before: impl Iterator<Item = char>, after: impl Iterator<Item = char>) -> (usize, usize) {
    let (mut before, mut after) = (before.peekable(), after.peekable());
    let in_line = |character: Option<&char>| character.map(|found| class_of(*found)).filter(|class| *class != CharacterClass::LineBreak);
    let Some(class) = in_line(after.peek()).or_else(|| in_line(before.peek())) else { return (0, 0) };
    let length_before = before.take_while(|character| class_of(*character) == class).map(char::len_utf8).sum();
    let length_after = after.take_while(|character| class_of(*character) == class).map(char::len_utf8).sum();
    (length_before, length_after)
}

#[cfg(test)]
#[path = "../tests/unit/word_lengths.rs"]
mod tests;
