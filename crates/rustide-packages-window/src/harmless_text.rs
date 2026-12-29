//! Makes the texts of strangers harmless before they are shown (NUGET-080), and shortens large numbers (NUGET-088).

use gpui::SharedString;
use rustide_user_interface::single_line;

/// What stands in the place of a character that is not shown.
const REPLACEMENT: char = char::REPLACEMENT_CHARACTER;

/// The units of a number of downloads, the largest first: how much one is, how much a thousandth of it is, and its sign.
const UNITS: [(u64, u64, &str); 4] = [(1_000_000_000_000, 1_000_000_000, "T"), (1_000_000_000, 1_000_000, "B"), (1_000_000, 1_000, "M"), (1_000, 1, "K")];

/// Returns what is shown for `character`: itself, a space for a tab, or U+FFFD for a control character and for one that turns the direction of writing.
pub(crate) const fn harmless_character(character: char) -> char {
    match character {
        '\t' => ' ',
        '\u{61C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => REPLACEMENT,
        other if other.is_control() => REPLACEMENT,
        other => other,
    }
}

/// Returns `text` in one line, cut off when it is far too long, with nothing in it that could reach out of its place.
pub(crate) fn harmless_line(text: &str) -> SharedString {
    let line = single_line(text);
    if line.chars().all(|character| harmless_character(character) == character) {
        line
    } else {
        line.chars().map(harmless_character).collect::<String>().into()
    }
}

/// Returns `count` with at most three digits that count, cut off and not rounded, such as `187M` (NUGET-088).
pub(crate) fn short_count(count: u64) -> String {
    let Some((unit, thousandth, sign)) = UNITS.into_iter().find(|(unit, ..)| count >= *unit) else { return count.to_string() };
    let whole = count.checked_div(unit).unwrap_or_default();
    let thousandths = count.checked_rem(unit).and_then(|rest| rest.checked_div(thousandth)).unwrap_or_default();
    let decimal_count = match whole {
        0..=9 => 2,
        10..=99 => 1,
        _ => 0,
    };
    let digits = format!("{thousandths:03}");
    let decimals = digits.get(..decimal_count).unwrap_or_default().trim_end_matches('0');
    if decimals.is_empty() { format!("{whole}{sign}") } else { format!("{whole}.{decimals}{sign}") }
}

#[cfg(test)]
#[path = "../tests/unit/harmless_text.rs"]
mod tests;
