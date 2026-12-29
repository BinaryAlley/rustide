//! How several texts stand in one argument of a command, such as the paths of several projects: separated by semicolons, and in double quotes where a text has
//! a semicolon itself.

/// What stands between two texts.
const SEPARATOR: char = ';';

/// What stands around a text that has a [`SEPARATOR`] in it, or spaces at its ends.
const QUOTE: char = '"';

/// Returns the texts that `argument` has between its separators, without the spaces around them and without those that are empty. One that begins with a quote
/// goes to the next quote, whatever is between them.
///
/// # Errors
///
/// Returns, as a sentence, that a quote has no other one, or that something stands behind it.
pub fn split_list_argument(argument: &str) -> Result<Vec<String>, String> {
    let mut pieces = Vec::new();
    let mut rest = argument.trim_start();
    while !rest.is_empty() {
        let (piece, behind) = if let Some(quoted) = rest.strip_prefix(QUOTE) {
            let (inside, after) = quoted.split_once(QUOTE).ok_or_else(|| "A path begins with a double quote and does not end with one.".to_owned())?;
            let (between, behind) = after.split_once(SEPARATOR).unwrap_or((after, ""));
            if !between.trim().is_empty() {
                return Err(format!("There is no {SEPARATOR} behind the path \"{inside}\"."));
            }
            (inside, behind)
        } else {
            let (plain, behind) = rest.split_once(SEPARATOR).unwrap_or((rest, ""));
            (plain.trim_end(), behind)
        };
        if !piece.is_empty() {
            pieces.push(piece.to_owned());
        }
        rest = behind.trim_start();
    }
    Ok(pieces)
}

/// Returns `text` as it stands among others in an argument that [`split_list_argument`] takes apart, or `None` when it has both what separates texts and what
/// stands around them.
pub fn list_argument_item(text: &str) -> Option<String> {
    if !text.contains(SEPARATOR) && !text.starts_with(QUOTE) && text.trim() == text {
        return Some(text.to_owned());
    }
    (!text.contains(QUOTE)).then(|| format!("{QUOTE}{text}{QUOTE}"))
}

#[cfg(test)]
#[path = "../tests/unit/list_argument.rs"]
mod tests;
