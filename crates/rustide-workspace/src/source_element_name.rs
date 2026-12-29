//! How the name of a source stands in the name of the element with its account: a character that the name of an element cannot have is written as `_x0020_`,
//! with its number in hexadecimal digits.

/// How many characters a written number has: `_x`, four digits and `_`.
const WRITTEN_LENGTH: usize = 7;

/// Returns the name of the element for the source `name`.
pub(crate) fn encoded_element_name(name: &str) -> String {
    let mut encoded = String::with_capacity(name.len());
    for (place, character) in name.char_indices() {
        let is_letter = character.is_alphabetic() || character == '_';
        let can_follow = place > 0 && (character.is_numeric() || matches!(character, '.' | '-'));
        let looks_written = name.get(place..).is_some_and(|rest| written_character(rest).is_some());
        if (is_letter || can_follow) && !looks_written {
            encoded.push(character);
        } else {
            let mut units = [0_u16; 2];
            encoded.extend(character.encode_utf16(&mut units).iter().map(|unit| format!("_x{unit:04X}_")));
        }
    }
    encoded
}

/// Returns the name of the source that the element `name` is for.
pub(crate) fn decoded_element_name(name: &str) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(name.len());
    let mut rest = name;
    while let Some(character) = rest.chars().next() {
        let length = if let Some(unit) = written_character(rest) {
            units.push(unit);
            WRITTEN_LENGTH
        } else {
            units.extend(character.encode_utf16(&mut [0_u16; 2]).iter());
            character.len_utf8()
        };
        rest = rest.get(length..).unwrap_or_default();
    }
    String::from_utf16_lossy(&units)
}

/// Returns the character that is written as its number at the beginning of `text`, if one is.
fn written_character(text: &str) -> Option<u16> {
    let digits = text.get(..WRITTEN_LENGTH)?.strip_prefix("_x")?.strip_suffix('_')?;
    digits.chars().all(|digit| digit.is_ascii_hexdigit()).then(|| u16::from_str_radix(digits, 16).ok()).flatten()
}

#[cfg(test)]
#[path = "../tests/unit/source_element_name.rs"]
mod tests;
