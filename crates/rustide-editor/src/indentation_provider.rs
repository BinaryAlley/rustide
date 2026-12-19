//! The [`IndentationProvider`] type.

use std::fmt;

use rustide_text::{LineIndex, TextSnapshot};

use crate::{
    EditorSettings,
    caret_navigation::{first_non_space, visual_column},
};

/// The most bytes of text the indentation of a line reads back through, so a caret placed in a very large file costs a
/// bounded amount (AGENTS.md rule 24). Each line read counts one byte more than its text, so empty lines count too.
pub(crate) const MAXIMUM_BYTES_READ_BACK: usize = 256 * 1_024;

/// The extension point that decides how deep a line of a language's text must be indented (EDITOR-129): where a caret
/// placed on an empty line stands (EDITOR-130), and how far Enter indents the text it moves to a new line (EDITOR-066).
/// A language registers one for its files; an editor without one indents a line like the nearest line above it that
/// holds any text ("Block" indenting).
///
/// The editor calls [`IndentationProvider::indentation`] on the user interface thread, each time a caret lands on an
/// empty line and for each line Enter makes, so a provider must answer at once and must not wait on anything outside
/// the frontend process (AGENTS.md rule 24): it may read only the snapshot it is given, and must not keep it. Its cost
/// must not grow with the size of the file beyond reading back from `line` to the construct that encloses it, and it
/// should stop reading after a bounded amount of text in pathological files. It may rely on the editor asking only for
/// lines of the snapshot, and on the snapshot being the current text, with every edit of the action already made.
pub trait IndentationProvider: fmt::Debug + Send + Sync {
    /// Returns how many display columns `line` of `snapshot` needs before its first character, tabs counted at
    /// `settings`' tab size, with one indentation level being `settings`' indent size. The answer does not depend on
    /// the white space `line` already starts with.
    fn indentation(&self, snapshot: &TextSnapshot, line: LineIndex, settings: &EditorSettings) -> usize;
}

/// Returns the indentation "Block" indenting gives `line`: that of the nearest line above it that holds anything but
/// spaces and tabs, or 0 when there is none within [`MAXIMUM_BYTES_READ_BACK`].
pub(crate) fn block_indentation(snapshot: &TextSnapshot, line: LineIndex, settings: &EditorSettings) -> usize {
    let mut bytes_read = 0_usize;
    let indexes = (0..line.get().min(snapshot.line_count())).rev().map(LineIndex::new);
    for (index, text) in indexes.zip(snapshot.line_texts_above(line)) {
        bytes_read = bytes_read.saturating_add(text.len()).saturating_add(1);
        if bytes_read > MAXIMUM_BYTES_READ_BACK {
            return 0;
        }
        if text.chars().any(|character| character != ' ' && character != '\t') {
            return line_indentation(snapshot, index, settings);
        }
    }
    0
}

/// Returns the display columns of the spaces and tabs `line` starts with, tabs counted at `settings`' tab size.
pub(crate) fn line_indentation(snapshot: &TextSnapshot, line: LineIndex, settings: &EditorSettings) -> usize {
    visual_column(snapshot, first_non_space(snapshot, line), settings.tab_size)
}

#[cfg(test)]
#[path = "../tests/unit/indentation_provider.rs"]
mod tests;
