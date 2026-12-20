//! Places in a text as input methods count them, by UTF-16 units.

/// How many bytes are counted at once when a place is looked up by UTF-16 units.
const BYTES_COUNTED_AT_ONCE: usize = 4_096;

/// Returns how many UTF-16 units `text` has: two for a character of four bytes, of which the first is at least 0xF0, and one for every other.
pub(crate) fn utf16_length(text: &str) -> usize {
    if text.is_ascii() { text.len() } else { text.chars().count().saturating_add(text.bytes().filter(|byte| *byte >= 0xF0).count()) }
}

/// Returns the byte offset of the UTF-16 position `units` in `text`, or its end past it.
pub(crate) fn offset_of_utf16(text: &str, units: usize) -> usize {
    let (mut offset, mut left) = (0_usize, units);
    // Most of a long text is passed in parts, which are quick to count.
    loop {
        let end = text.floor_char_boundary(offset.saturating_add(BYTES_COUNTED_AT_ONCE));
        let length = text.get(offset..end).map_or(0, utf16_length);
        if length == 0 || length > left {
            break;
        }
        left = left.saturating_sub(length);
        offset = end;
    }
    for character in text.get(offset..).unwrap_or_default().chars() {
        if left == 0 {
            break;
        }
        left = left.saturating_sub(character.len_utf16());
        offset = offset.saturating_add(character.len_utf8());
    }
    offset
}

#[cfg(test)]
#[path = "../tests/unit/utf16_offsets.rs"]
mod tests;
