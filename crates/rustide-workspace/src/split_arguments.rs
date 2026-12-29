//! The [`split_arguments`] function.

/// Returns the arguments that a program gets from the command line `text` (DEBUGRUN-181), as the documented rules for programs on Windows say:
///
/// - Spaces and tabs outside of double quotes separate arguments, and an empty pair of quotes is an empty argument.
/// - Backslashes count only before a quote. Two of them are one there, and one that is left over makes the quote a part of the argument.
/// - Two quotes inside of quotes are one quote that is a part of the argument.
pub(crate) fn split_arguments(text: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current: Option<String> = None;
    let mut is_quoted = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            ' ' | '\t' if !is_quoted => arguments.extend(current.take()),
            '\\' => {
                let mut backslashes = String::from('\\');
                while let Some(another) = characters.next_if_eq(&'\\') {
                    backslashes.push(another);
                }
                let argument = current.get_or_insert_default();
                if characters.peek() == Some(&'"') {
                    argument.extend(backslashes.chars().skip(1).step_by(2));
                    if !backslashes.len().is_multiple_of(2) {
                        argument.extend(characters.next());
                    }
                } else {
                    argument.push_str(&backslashes);
                }
            }
            '"' => {
                let argument = current.get_or_insert_default();
                match characters.next_if(|next| is_quoted && *next == '"') {
                    Some(quote) => argument.push(quote),
                    None => is_quoted = !is_quoted,
                }
            }
            other => current.get_or_insert_default().push(other),
        }
    }
    arguments.extend(current);
    arguments
}

#[cfg(test)]
#[path = "../tests/unit/split_arguments.rs"]
mod tests;
