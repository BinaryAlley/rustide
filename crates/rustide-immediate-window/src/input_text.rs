//! What can be run in the sheet: which texts are taken, their lines, and what of a line the debugger is asked (IMMEDIATE-003, IMMEDIATE-022).

use std::{iter, ops::Range};

use rustide_text::disguises;

/// The most characters that a text can have.
const MAXIMUM_CHARACTERS: usize = 65_536;

/// Checks that the sheet can take `text`: it is not too long, and shows what it is.
///
/// # Errors
///
/// Returns why not, as a sentence that repeats nothing of the text.
pub(crate) fn check_text(text: &str) -> Result<(), String> {
    if text.chars().nth(MAXIMUM_CHARACTERS).is_some() {
        return Err("The text has more than 65,536 characters.".to_owned());
    }
    if text.chars().any(|character| disguises(character) && !matches!(character, '\t' | '\n' | '\r')) {
        return Err("The text has a character that cannot be seen, so the sheet could show something else than what is run.".to_owned());
    }
    Ok(())
}

/// Checks that the last line can take `text`: the sheet can take it, and it has no line break.
///
/// # Errors
///
/// Returns why not, as a sentence that repeats nothing of the text.
pub(crate) fn check_line(text: &str) -> Result<(), String> {
    check_text(text)?;
    if has_line_break(text) { Err("The last line takes one line of text.".to_owned()) } else { Ok(()) }
}

/// Returns whether `text` has a line break.
pub(crate) fn has_line_break(text: &str) -> bool {
    text.contains(['\n', '\r'])
}

/// Returns the lines of `text`, which end with LF, CRLF or CR. A line break at the very end begins no further line.
pub(crate) fn split_lines(text: &str) -> impl Iterator<Item = &str> + Clone {
    let ended = text.strip_suffix("\r\n").or_else(|| text.strip_suffix(['\n', '\r'])).unwrap_or(text);
    let mut rest = Some(ended);
    iter::from_fn(move || {
        let current = rest.take()?;
        let Some((line, after)) = current.find(['\n', '\r']).and_then(|position| current.split_at_checked(position)) else { return Some(current) };
        rest = after.strip_prefix("\r\n").or_else(|| after.strip_prefix(['\n', '\r']));
        Some(line)
    })
}

/// Returns which bytes of `before` were replaced, and by what, to make it `after`, whose caret is before the byte `caret` then; `None` when nothing changed.
/// What stands behind the caret has been there before as far as possible, so that typing the same character again counts as put in where the caret was.
pub(crate) fn changed_part<'a>(before: &str, after: &'a str, caret: usize) -> Option<(Range<usize>, &'a str)> {
    if before == after {
        return None;
    }
    let (_, behind_caret) = after.split_at_checked(caret).unwrap_or((after, ""));
    let end_length = common_length(before.chars().rev(), behind_caret.chars().rev());
    let old = before.get(..before.len().saturating_sub(end_length)).unwrap_or_default();
    let new = after.get(..after.len().saturating_sub(end_length)).unwrap_or_default();
    let start = common_length(old.chars(), new.chars());
    Some((start..old.len(), new.get(start..).unwrap_or_default()))
}

/// Returns how many bytes the characters take that `first` and `second` begin with alike.
fn common_length(first: impl Iterator<Item = char>, second: impl Iterator<Item = char>) -> usize {
    first.zip(second).take_while(|(one, other)| one == other).map(|(character, _)| character.len_utf8()).sum()
}

/// Returns the lines of `text` that have something to run.
pub(crate) fn runnable_lines(text: &str) -> Vec<String> {
    split_lines(text).filter(|line| !expression_of(line).is_empty()).map(str::to_owned).collect()
}

/// Returns what the debugger is asked for `line`: the line without the question mark that can stand in front, which the debugger does not know. It is empty
/// when there is nothing to run.
pub(crate) fn expression_of(line: &str) -> &str {
    line.get(input_start(line)..).unwrap_or_default().trim_end()
}

/// Returns where in `line` that begins which the debugger is asked: behind the white space in front and the question mark that can stand there. It is the end
/// of a line with nothing to run.
pub(crate) fn input_start(line: &str) -> usize {
    let trimmed = line.trim_start();
    let input = trimmed.strip_prefix('?').map_or(trimmed, str::trim_start);
    line.len().saturating_sub(input.len())
}

#[cfg(test)]
#[path = "../tests/unit/input_text.rs"]
mod tests;
