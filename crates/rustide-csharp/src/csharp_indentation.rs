//! The [`CSharpIndentationProvider`] type.

use rustide_editor::{BraceIndentationProvider, EditorSettings, IndentationProvider};
use rustide_text::{LineIndex, TextSnapshot};

/// Gives the indentation a line of C# needs (EDITOR-129): the block rule of [`BraceIndentationProvider`], with the lines
/// of a `switch` section one level deeper than its `case` or `default` label.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CSharpIndentationProvider {
    /// The block rule, given C#'s section labels.
    braces: BraceIndentationProvider,
}

impl Default for CSharpIndentationProvider {
    fn default() -> Self {
        Self { braces: BraceIndentationProvider::with_section_labels(is_switch_label) }
    }
}

impl IndentationProvider for CSharpIndentationProvider {
    fn indentation(&self, snapshot: &TextSnapshot, line: LineIndex, settings: &EditorSettings) -> usize {
        self.braces.indentation(snapshot, line, settings)
    }
}

/// Returns whether `text`, a line without its leading white space, starts with a `switch` section's label: `case`
/// followed by its pattern, or `default` followed by its colon. A `default(...)` expression and a `goto case` statement
/// are not labels.
fn is_switch_label(text: &str) -> bool {
    let is_case = text.strip_prefix("case").and_then(|after| after.chars().next()).is_some_and(|next| !next.is_alphanumeric() && next != '_');
    let is_default = text.strip_prefix("default").is_some_and(|after| after.trim_start_matches([' ', '\t']).starts_with(':'));
    is_case || is_default
}

#[cfg(test)]
#[path = "../tests/unit/csharp_indentation.rs"]
mod tests;
