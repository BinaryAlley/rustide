//! Cleaning what the client of a container engine printed before it is shown, given to an agent or noted anywhere (CONTAINERS-113).

use std::{iter::Peekable, str::Chars};

/// How many characters a text of one line keeps.
pub(crate) const LINE_LIMIT: usize = 1_024;

/// How many characters a line of a log or of a description keeps.
pub(crate) const LONG_LINE_LIMIT: usize = 4_096;

/// How many lines an error of the client keeps.
pub(crate) const ERROR_LINE_LIMIT: usize = 20;

/// What stands at the end of a text that was cut.
const CUT_MARK: &str = "...";

/// The character that starts an escape sequence of a terminal.
const ESCAPE: char = '\u{1b}';

/// The one character that stands for an escape and `[`.
const SEQUENCE_INTRODUCER: char = '\u{9b}';

/// Returns `text` as one line that is safe to show: without the escape sequences of a terminal, without control characters, of which a tab becomes a space,
/// without the characters that turn the direction of text around, and cut after `limit` characters with three dots.
pub(crate) fn clean_line(text: &str, limit: usize) -> String {
    let mut cleaned = String::new();
    let mut count = 0_usize;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        let kept = match character {
            ESCAPE => {
                skip_escape_sequence(&mut characters);
                continue;
            }
            SEQUENCE_INTRODUCER => {
                skip_control_sequence(&mut characters);
                continue;
            }
            '\t' => ' ',
            _ if character.is_control() || turns_direction(character) => continue,
            _ => character,
        };
        if count == limit {
            cleaned.push_str(CUT_MARK);
            break;
        }
        cleaned.push(kept);
        count += 1;
    }
    cleaned
}

/// Returns `text` of several lines with each line cleaned as [`clean_line`] does with [`LINE_LIMIT`], without empty lines, and without the lines after the
/// first `line_limit`.
pub(crate) fn clean_lines(text: &str, line_limit: usize) -> String {
    let lines: Vec<String> = text.lines().map(|line| clean_line(line, LINE_LIMIT)).filter(|line| !line.trim().is_empty()).take(line_limit).collect();
    lines.join("\n")
}

/// Returns whether `character` turns the direction of the text after it around, or ends that.
const fn turns_direction(character: char) -> bool {
    matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Skips the rest of an escape sequence whose escape character was read: a control sequence, a string that ends with a bell or a string end, or a sequence
/// of intermediate characters and a last one.
fn skip_escape_sequence(characters: &mut Peekable<Chars<'_>>) {
    match characters.next() {
        Some('[') => skip_control_sequence(characters),
        Some(']' | 'P' | 'X' | '^' | '_') => skip_string(characters),
        Some(' '..='/') => {
            while characters.next_if(|next| matches!(next, ' '..='/')).is_some() {}
            let _last: Option<char> = characters.next_if(|next| matches!(next, '0'..='~'));
        }
        Some(_) | None => {}
    }
}

/// Skips the rest of a control sequence: its parameters, its intermediate characters and its last character.
fn skip_control_sequence(characters: &mut Peekable<Chars<'_>>) {
    while characters.next_if(|next| matches!(next, '0'..='?')).is_some() {}
    while characters.next_if(|next| matches!(next, ' '..='/')).is_some() {}
    let _last: Option<char> = characters.next_if(|next| matches!(next, '@'..='~'));
}

/// Skips a string of a terminal up to the bell or the string end that closes it, or to the end of the text.
fn skip_string(characters: &mut Peekable<Chars<'_>>) {
    while let Some(character) = characters.next() {
        match character {
            '\u{7}' | '\u{9c}' => return,
            ESCAPE => {
                let _backslash: Option<char> = characters.next_if_eq(&'\\');
                return;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/clean_text.rs"]
mod tests;
