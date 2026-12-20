//! The lines that the ignore commands add to `.gitignore` (GITCHANGES-065, GITCHANGES-083).

use crate::RepositoryPath;

/// Returns the `.gitignore` pattern that matches the file or folder at `path` in the repository's top folder, anchored there with a leading slash.
///
/// # Errors
///
/// Returns why the path cannot be written as one line of `.gitignore`, in a sentence: it contains a line break or a NUL character.
pub(crate) fn path_pattern(path: &RepositoryPath) -> Result<String, String> {
    if path.as_bytes().iter().any(|byte| matches!(byte, b'\n' | b'\r' | 0)) {
        return Err(format!("{} has a line break or NUL character in its name, which .gitignore cannot hold.", path.to_shown_text()));
    }
    Ok(format!("/{}", escape(path.as_bytes())))
}

/// Returns the `.gitignore` pattern for the extension of the file at `path`, such as `*.log`, or the file's path when it has no extension.
///
/// # Errors
///
/// Returns why the path cannot be written as one line of `.gitignore`, in a sentence.
pub(crate) fn extension_pattern(path: &RepositoryPath) -> Result<String, String> {
    let bytes = path.as_bytes();
    let name = bytes.iter().rposition(|byte| *byte == b'/').map_or(bytes, |slash| bytes.get(slash.saturating_add(1)..).unwrap_or_default());
    let dot = name.iter().rposition(|byte| *byte == b'.');
    match dot.filter(|dot| *dot > 0 && dot.saturating_add(1) < name.len()) {
        Some(dot) => {
            let extension = name.get(dot.saturating_add(1)..).unwrap_or_default();
            Ok(format!("*.{}", escape(extension)))
        }
        None => path_pattern(path),
    }
}

/// Returns `bytes` as a gitignore pattern, with the characters that have a special meaning escaped.
///
/// Spaces at the end are escaped too, because Git drops them from a pattern that ends with one (GITCHANGES-083).
fn escape(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let last_significant = text.trim_end_matches(' ').len();
    let mut pattern = String::new();
    for (position, character) in text.char_indices() {
        if matches!(character, '\\' | '*' | '?' | '[' | ']' | '#' | '!') || (character == ' ' && position >= last_significant) {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern
}

/// Returns the contents of a `.gitignore` file after the lines `entries` were added to `existing`. Lines that are there already are not added again, and a
/// line break separates new lines from what was there.
pub(crate) fn with_entries(existing: &[u8], entries: &[String]) -> Vec<u8> {
    let mut content = existing.to_vec();
    for entry in entries {
        let is_present = existing.split(|byte| *byte == b'\n').any(|line| line.strip_suffix(b"\r").unwrap_or(line) == entry.as_bytes());
        let is_in_content = content.split(|byte| *byte == b'\n').any(|line| line.strip_suffix(b"\r").unwrap_or(line) == entry.as_bytes());
        if is_present || is_in_content {
            continue;
        }
        if !content.is_empty() && !content.ends_with(b"\n") {
            content.push(b'\n');
        }
        content.extend_from_slice(entry.as_bytes());
        content.push(b'\n');
    }
    content
}

#[cfg(test)]
#[path = "../tests/unit/ignore_rules.rs"]
mod tests;
