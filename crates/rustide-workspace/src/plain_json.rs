//! The [`plain_json`] function.

use std::{iter::Peekable, str::Chars};

/// Returns `text`, which is JSON as people write it by hand, without its comments and without the commas after a last entry (DEBUGRUN-180). Spaces stand in
/// their place, so that everything else keeps its line and column. A comment that never ends stays, so that whoever reads the text finds it wrong.
pub(crate) fn plain_json(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    // A comma and what follows it, until it is known whether another entry comes.
    let mut held = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        let blank = match character {
            '/' => blank_comment(&mut characters),
            _ if character.is_ascii_whitespace() => Some(character.to_string()),
            _ => None,
        };
        if let Some(blank) = blank {
            let target = if held.is_empty() { &mut plain } else { &mut held };
            target.push_str(&blank);
            continue;
        }
        if matches!(character, '}' | ']') {
            held = held.replace(',', " ");
        }
        plain.push_str(&held);
        held.clear();
        match character {
            // Before any entry it is a mistake, which stays.
            ',' if !plain.trim_end().ends_with(['{', '[']) => held.push(','),
            '"' => {
                plain.push('"');
                copy_text(&mut characters, &mut plain);
            }
            other => plain.push(other),
        }
    }
    plain.push_str(&held);
    plain
}

/// Takes the comment out of `characters` whose first slash was just taken, and returns as many spaces as it has bytes, with its line breaks. Returns `None`,
/// and takes nothing, when no comment that ends begins there.
fn blank_comment(characters: &mut Peekable<Chars<'_>>) -> Option<String> {
    let mut ahead = characters.clone();
    let mut blank = String::from(" ");
    let is_block = match ahead.next() {
        Some('/') => false,
        Some('*') => true,
        Some(_) | None => return None,
    };
    blank.push(' ');
    let mut before = ' ';
    loop {
        match ahead.peek().copied() {
            Some('\n') | None if !is_block => break,
            None => return None,
            Some(character) => {
                ahead.next();
                if character == '\n' {
                    blank.push(character);
                } else {
                    blank.extend((0..character.len_utf8()).map(|_| ' '));
                }
                if is_block && before == '*' && character == '/' {
                    break;
                }
                before = character;
            }
        }
    }
    *characters = ahead;
    Some(blank)
}

/// Moves the rest of the text whose first quote was just taken from `characters` to `plain`, with its last quote.
fn copy_text(characters: &mut Peekable<Chars<'_>>, plain: &mut String) {
    let mut is_escaped = false;
    for character in characters.by_ref() {
        plain.push(character);
        match character {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '"' => return,
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/plain_json.rs"]
mod tests;
