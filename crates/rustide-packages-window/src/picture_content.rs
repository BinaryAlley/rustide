//! Reads the Base64 in which the host sends the picture of a package (NUGET-052).

/// Returns the bytes that `text` stands for, or `None` when it is no Base64 with the usual letters.
pub(crate) fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let letters = text.trim_end_matches('=');
    let mut decoded = Vec::with_capacity(letters.len().saturating_mul(3).saturating_div(4));
    // Each letter brings six bits; whenever there are eight, they are a byte.
    let (mut bits, mut bit_count) = (0_u32, 0_u32);
    for letter in letters.bytes() {
        bits = (bits << 6_u32) | u32::from(value_of(letter)?);
        bit_count = bit_count.saturating_add(6);
        if bit_count >= 8 {
            bit_count = bit_count.saturating_sub(8);
            decoded.push(u8::try_from((bits >> bit_count) & 0xFF).ok()?);
        }
        bits &= 0xFF;
    }
    Some(decoded)
}

/// Returns the six bits that `letter` stands for, or `None` when it stands for none.
const fn value_of(letter: u8) -> Option<u8> {
    match letter {
        b'A'..=b'Z' => Some(letter.wrapping_sub(b'A')),
        b'a'..=b'z' => Some(letter.wrapping_sub(b'a').wrapping_add(26)),
        b'0'..=b'9' => Some(letter.wrapping_sub(b'0').wrapping_add(52)),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/picture_content.rs"]
mod tests;
