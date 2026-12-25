//! The characters that turn the direction of writing, and all that make a text look like another one.

/// Returns whether `character` is an invisible mark that turns the direction of the writing around it. With such a mark a text can look like another one, so
/// what comes from a program is shown without them where that matters, and the editor can show them (INVISCHAR-010).
pub const fn turns_direction(character: char) -> bool {
    matches!(character, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Returns whether `character` can make a name or a line look like another one: a control character, a separator of lines or paragraphs, or a mark that turns
/// the direction ([`turns_direction`]). What somebody else has chosen is shown with U+FFFD in its place (QUESTION-068, MEMPROF-148).
pub const fn disguises(character: char) -> bool {
    character.is_control() || matches!(character, '\u{2028}' | '\u{2029}') || turns_direction(character)
}

#[cfg(test)]
#[path = "../tests/unit/text_direction.rs"]
mod tests;
