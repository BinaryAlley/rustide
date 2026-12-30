//! Finding where a class is declared ([`class_place`]). The results name only its lines with code (COVERAGE-056).

use std::{iter, ops::Range};

use rustide_workspace::SourcePosition;

/// The words that stand before the name of a type where it is declared.
const TYPE_WORDS: [&str; 5] = ["class", "struct", "record", "interface", "enum"];

/// Returns the place of the name of `class`, which the results call so, where `text` declares it: the last such place up to `first_line`, the first line of
/// the class with results, or the first one behind it. It is the beginning of `first_line` when there is none. This goes through the whole text, so it belongs
/// on a background thread.
pub(crate) fn class_place(text: &str, class: &str, first_line: u32) -> SourcePosition {
    let own = class.rsplit(['/', '.']).next().unwrap_or(class);
    // The number of type parameters stands behind the name of a generic type.
    let name = own.split('`').next().unwrap_or(own);
    let mut found = SourcePosition { line: first_line, column: None };
    let mut is_found = false;
    for (line, line_text) in (1_u32..).zip(text.lines()) {
        if is_found && line > first_line {
            break;
        }
        if let Some(column) = declared_in(line_text, name) {
            found = SourcePosition { line, column: Some(column) };
            is_found = true;
        }
    }
    found
}

/// Returns the column of `name`, counted from 1 in UTF-16 units, where `line` declares a type called so.
fn declared_in(line: &str, name: &str) -> Option<u32> {
    if name.is_empty() {
        return None;
    }
    let code = line.trim_start();
    if code.starts_with("//") || code.starts_with('*') {
        return None;
    }
    let is_word = |character: char| character.is_alphanumeric() || character == '_';
    let place = words(line).skip_while(|word| !line.get(word.clone()).is_some_and(|text| TYPE_WORDS.contains(&text)));
    // A record can be a class or a structure, which is one more word before the name.
    let declared = place.skip(1).find(|word| !line.get(word.clone()).is_some_and(|text| TYPE_WORDS.contains(&text)))?;
    let is_name = line.get(declared.clone()) == Some(name) && line.get(..declared.start).is_some_and(|before| !before.ends_with(is_word));
    let units = line.get(..declared.start).filter(|_| is_name)?.encode_utf16().count();
    u32::try_from(units.saturating_add(1)).ok()
}

/// Returns where the words of `line` are, from left to right.
fn words(line: &str) -> impl Iterator<Item = Range<usize>> {
    let mut rest = 0;
    iter::from_fn(move || {
        let is_word = |character: char| character.is_alphanumeric() || character == '_';
        let start = rest + line.get(rest..)?.find(is_word)?;
        let end = line.get(start..)?.find(|character: char| !is_word(character)).map_or(line.len(), |length| start + length);
        rest = end;
        Some(start..end)
    })
}

#[cfg(test)]
#[path = "../tests/unit/class_place.rs"]
mod tests;
