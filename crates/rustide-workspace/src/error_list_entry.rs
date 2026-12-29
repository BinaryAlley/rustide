//! The [`ErrorListEntry`] type.

use crate::{EntryPlace, EntryProject, Severity};

/// The most characters of a text that its lines hold (ERRORLIST-004).
const MOST_CHARACTERS: usize = 10_000;

/// The most lines that a text is shown on (ERRORLIST-004).
const MOST_LINES: usize = 500;

/// The line that stands below the others when there are more than are shown.
const MORE_LINES: &str = "...";

/// An error, a warning or a message as it is added to the Error List.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorListEntry {
    /// How serious it is.
    pub severity: Severity,
    /// Its code, such as `CS0103`.
    pub code: Option<String>,
    /// What it says. The text may have several lines.
    pub description: String,
    /// The project it belongs to.
    pub project: Option<EntryProject>,
    /// The place it points to.
    pub place: Option<EntryPlace>,
    /// The program or task it comes from.
    pub tool: Option<String>,
    /// The address of its documentation. Whoever made the message chose it, so it can be anything.
    pub help_address: Option<String>,
    /// The explanation of the rule that found it, which the Error List shows as its details (ERRORLIST-029).
    pub explanation: Option<String>,
}

impl ErrorListEntry {
    /// Returns the lines of the description as the Error List shows them, at least one (ERRORLIST-004). White space at the end and empty lines at the beginning
    /// are left out. Of a text that never ends these are the first lines, and one that says that there are more.
    pub fn description_lines(&self) -> Vec<&str> {
        lines_of(&self.description)
    }

    /// Returns how many lines the description has below the first one.
    pub(crate) fn further_line_count(&self) -> usize {
        // Nearly every description has one line.
        if self.description.contains(is_line_break) { self.description_lines().len().saturating_sub(1) } else { 0 }
    }

    /// Returns whether there is an explanation to show.
    pub fn has_explanation(&self) -> bool {
        self.explanation.as_ref().is_some_and(|text| !text.trim_start().is_empty())
    }

    /// Returns the lines of the explanation, with the limits of [`Self::description_lines`], or none when there is no explanation.
    pub fn explanation_lines(&self) -> Vec<&str> {
        self.explanation.as_deref().filter(|_| self.has_explanation()).map(lines_of).unwrap_or_default()
    }
}

/// Returns the lines of `text`, at least one.
fn lines_of(text: &str) -> Vec<&str> {
    let whole = text.trim_end().trim_start_matches(is_line_break);
    let shown = whole.char_indices().nth(MOST_CHARACTERS).and_then(|(end, _)| whole.get(..end)).unwrap_or(whole);
    let (mut lines, mut rest) = (Vec::new(), shown);
    while let Some((line, further)) = rest.find(is_line_break).and_then(|end| rest.split_at_checked(end)) {
        lines.push(line);
        if lines.len() >= MOST_LINES {
            lines.push(MORE_LINES);
            return lines;
        }
        rest = further.strip_prefix("\r\n").or_else(|| further.strip_prefix(is_line_break)).unwrap_or_default();
    }
    lines.push(rest);
    if lines.len() > 1 && shown.len() < whole.len() {
        lines.push(MORE_LINES);
    }
    lines
}

/// Returns whether `character` ends a line.
const fn is_line_break(character: char) -> bool {
    matches!(character, '\n' | '\r')
}

#[cfg(test)]
#[path = "../tests/unit/error_list_entry.rs"]
mod tests;
