//! How the history draws an author's picture: the initials of the name and the color worked out from it (GITHISTORY-035).

/// Returns the initials of `name`: the first letter of its first two words in capitals, or the first letter of the only word.
pub(crate) fn initials(name: &str) -> String {
    let mut words = name.split_whitespace().filter(|word| !word.is_empty());
    let mut letters: Vec<char> = Vec::new();
    if let Some(first) = words.next().and_then(|word| word.chars().next()) {
        letters.push(first.to_uppercase().next().unwrap_or(first));
    }
    if let Some(second) = words.next().and_then(|word| word.chars().next()) {
        letters.push(second.to_uppercase().next().unwrap_or(second));
    }
    letters.into_iter().collect()
}

/// Returns which color, from `0` to `count - 1`, the author called `name` takes: a fixed calculation from the name, the same on every
/// computer and after every start (GITHISTORY-035).
pub(crate) fn color_index(name: &str, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    for byte in name.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    usize::try_from(hash % count as u64).unwrap_or(0)
}

#[cfg(test)]
#[path = "../tests/unit/history_author.rs"]
mod tests;
