//! The [`ReadyText`] type.

use rustide_editor::Indentation;
use rustide_text::{LineEnding, TextEncoding, TextSnapshot, TextVersion};
use rustide_workspace::TextFile;

/// The text of a file that was made ready for an editor.
///
/// Making it takes the longer the longer the text is, so whoever reads a text makes it where it is read, on a background thread (COMPARE-111, AGENTS.md rule
/// 24).
#[derive(Debug, Clone)]
pub struct ReadyText {
    /// The text. Its version is the first one, until an editor gives it one of its own.
    pub(crate) snapshot: TextSnapshot,
    /// What its lines are indented with, when that can be told.
    pub(crate) indentation: Option<Indentation>,
    /// The encoding it was read in.
    pub(crate) encoding: TextEncoding,
    /// The line ending of its first line, unless it has a single one.
    pub(crate) first_line_ending: Option<LineEnding>,
    /// The line ending that new lines get, unless whoever has read it does not say.
    pub(crate) line_ending: Option<LineEnding>,
}

impl ReadyText {
    /// Returns the text, for a feature that compares it itself.
    pub const fn snapshot(&self) -> &TextSnapshot {
        &self.snapshot
    }
}

impl From<TextFile> for ReadyText {
    fn from(file: TextFile) -> Self {
        let TextFile { text, encoding, line_ending } = file;
        Self {
            snapshot: TextSnapshot::new(&text, TextVersion::default()),
            indentation: Indentation::detect(&text),
            encoding,
            first_line_ending: LineEnding::detect(&text),
            line_ending,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/ready_text.rs"]
mod tests;
