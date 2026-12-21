//! The [`GitMessage`] type.

use std::ops::Range;

/// What stands for a part of an address that can be secret.
const REMOVED: &str = "***";

/// The characters that can follow an address in a sentence and do not belong to it.
const CLOSING_CHARACTERS: [char; 9] = ['\'', '"', '>', ')', ']', ',', '.', ';', ':'];

/// What Git wrote about a problem, without what can be secret in the addresses it names (GITBASE-036, GITBASE-091).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitMessage {
    /// The text.
    text: String,
    /// Whether the beginning was left out.
    is_shortened: bool,
}

impl GitMessage {
    /// The most bytes of a message that are kept (GITBASE-094).
    pub const MAXIMUM_LENGTH: usize = 64 * 1024;

    /// Creates the message from what Git wrote. Of a long one the end is kept, where Git says why it failed.
    pub fn from_output(output: &[u8]) -> Self {
        let written = String::from_utf8_lossy(output).replace("\r\n", "\n");
        // The secrets go first: in a shortened text, the beginning of an address may be missing, and what is left of it looks like any other text.
        let mut text = without_secrets(written.trim_end());
        let surplus = text.ceil_char_boundary(text.len().saturating_sub(Self::MAXIMUM_LENGTH));
        if surplus > 0 {
            text = text.split_off(surplus);
        }
        Self { text, is_shortened: surplus > 0 }
    }

    /// Returns the text.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Returns the first line that names the reason, as far as that can be told: one that Git marks as an error, one that a server rejected, or else the first
    /// one that is no mere hint. It is empty only when the message is.
    pub(crate) fn reason(&self) -> &str {
        let lines = || self.text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("hint:"));
        let first_with = |beginnings: [&str; 2]| lines().find(|line| beginnings.iter().any(|beginning| line.starts_with(beginning)));
        let rejected = lines().find(|line| line.contains("[rejected]") || line.contains("[remote rejected]"));
        // When there is nothing to commit, Git says so without calling it an error, after a line that only names the branch.
        rejected.or_else(|| first_with(["fatal:", "error:"])).or_else(|| first_with(["nothing ", "no changes "])).or_else(|| lines().next()).unwrap_or_default()
    }

    /// Returns whether the message was longer and only its end is left.
    pub const fn is_shortened(&self) -> bool {
        self.is_shortened
    }
}

/// Returns `address` without what can be secret in it (GITBASE-036, GITBASE-091).
pub(crate) fn redact_address(address: &str) -> String {
    without_secrets(address.trim())
}

/// Returns `text` without what can be secret in its addresses. The work grows with the length of the text only, because a repository can make Git write
/// anything.
fn without_secrets(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    for word in text.split_inclusive(char::is_whitespace) {
        add_without_secrets(word, &mut kept);
    }
    kept
}

/// Adds `word`, which can hold several addresses, to `kept` without what can be secret.
fn add_without_secrets(word: &str, kept: &mut String) {
    let last_at_sign = word.rfind('@');
    let mut position = 0;
    while let Some(found) = part(word, position..word.len()).find("://") {
        let start = position.saturating_add(found).saturating_add("://".len());
        kept.push_str(part(word, position..start));
        position = start;
        if let Some(user_end) = user_end(word, start, last_at_sign) {
            kept.push_str(REMOVED);
            position = user_end;
        }
        let address = part(word, position..word.len());
        let own_length = address.find("://").unwrap_or(address.len());
        if let Some(path_length) = part(address, 0..own_length).find(['?', '#']) {
            kept.push_str(part(address, 0..path_length));
            kept.push_str(REMOVED);
            let is_after_address = |character: char| character.is_whitespace() || CLOSING_CHARACTERS.contains(&character);
            position = word.trim_end_matches(is_after_address).len().max(position.saturating_add(path_length));
        }
    }
    kept.push_str(part(word, position..word.len()));
}

/// Returns where the user name and the password of the address at `start` of `word` end, if it has any. `last_at_sign` is the place of the last "@" of the
/// word.
fn user_end(word: &str, start: usize, last_at_sign: Option<usize>) -> Option<usize> {
    let address = part(word, start..word.len());
    let host = address.split('/').next().unwrap_or(address);
    if let Some(at_sign) = host.rfind('@') {
        return Some(start.saturating_add(at_sign));
    }
    // A password can hold a slash that should have been escaped. Git refuses such an address, and repeats it. What follows the colon is then no port.
    let has_password = host.split_once(':').is_some_and(|(_, port)| port.bytes().any(|byte| !byte.is_ascii_digit()));
    last_at_sign.filter(|at_sign| has_password && *at_sign > start)
}

/// Returns the part of `text` in `range`, whose ends are places that were found in it.
fn part(text: &str, range: Range<usize>) -> &str {
    text.get(range).unwrap_or_default()
}

#[cfg(test)]
#[path = "../tests/unit/git_message.rs"]
mod tests;
