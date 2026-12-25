//! The characters that turn the direction of writing.

/// Returns whether `character` is an invisible mark that turns the direction of the writing around it. With such a mark a text can look like another one, so
/// what comes from a program is shown without them where that matters, and the editor can show them (INVISCHAR-010).
pub const fn turns_direction(character: char) -> bool {
    matches!(character, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
#[path = "../tests/unit/text_direction.rs"]
mod tests;
