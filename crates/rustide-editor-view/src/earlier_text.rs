//! The [`EarlierText`] type: what a comparison has at its left (COMPARE-061 to COMPARE-064).

use std::{fmt, path::Path, sync::Arc, time::SystemTime};

use gpui::SharedString;
use rustide_text::{LineEnding, TextEncoding};
use rustide_workspace::TextFile;

/// The most bytes that a version at the left of a comparison has. Whoever reads one for it reads no more, and tells a larger one as [`EarlierText::NotShown`].
pub const MAXIMUM_COMPARED_BYTES: usize = 16 * 1024 * 1024;

/// What the commands of an editor say whose version has no text.
const NO_TEXT: &str = "This version has no text that can be shown.";

/// What whoever has read an earlier version of a file found.
#[derive(Debug, Clone)]
pub enum EarlierText {
    /// Its text.
    File(TextFile),
    /// The file did not exist in that version.
    Missing,
    /// It is there, but no text, or a too large one.
    NotShown(VersionWithoutText),
    /// It could not be read.
    Unreadable {
        /// Which version cannot be read and why, in a sentence.
        reason: SharedString,
        /// Reads it again.
        reading: VersionReading,
    },
}

/// What is told of a version in place of its text (COMPARE-062).
#[derive(Debug, Clone)]
pub struct VersionWithoutText {
    /// Why its text is not shown, in a sentence.
    pub reason: SharedString,
    /// Its size in bytes, unless that is not known.
    pub size: Option<u64>,
    /// When it was made, unless that is not known.
    pub date: Option<SystemTime>,
    /// Finds out whether the file as it is now is the same.
    pub check: SameVersionCheck,
}

/// Reads an earlier version again. It blocks, so the comparison calls it on a background thread (AGENTS.md rule 24).
#[derive(Clone)]
pub struct VersionReading(Arc<dyn Fn() -> EarlierText + Send + Sync>);

/// Finds out whether a file holds the same as an earlier version. It blocks, so the comparison calls it on a background thread (AGENTS.md rule 24).
#[derive(Clone)]
pub struct SameVersionCheck(Arc<dyn Fn(&Path) -> Option<bool> + Send + Sync>);

/// What a comparison keeps of the version at its left beside the text, which its editor has.
#[derive(Debug, Clone)]
pub(crate) enum EarlierSide {
    /// It has a text, which was written like this.
    Text {
        /// The encoding.
        encoding: TextEncoding,
        /// The line ending, unless it has a single line.
        line_ending: Option<LineEnding>,
    },
    /// The file did not exist.
    Missing,
    /// It is there without a text that is shown.
    NotShown(VersionWithoutText),
    /// It could not be read.
    Unreadable {
        /// Why not.
        reason: SharedString,
        /// Reads it again.
        reading: VersionReading,
    },
}

impl EarlierText {
    /// Returns what the comparison keeps, and the text for its editor or what the commands of that say without one.
    pub(crate) fn into_side(self) -> (EarlierSide, Result<TextFile, String>) {
        match self {
            Self::File(file) => {
                let side = EarlierSide::Text { encoding: file.encoding, line_ending: LineEnding::detect(&file.text) };
                (side, Ok(file))
            }
            Self::Missing => (EarlierSide::Missing, Ok(empty_text())),
            Self::NotShown(version) => (EarlierSide::NotShown(version), Err(NO_TEXT.to_owned())),
            Self::Unreadable { reason, reading } => {
                let message = reason.to_string();
                (EarlierSide::Unreadable { reason, reading }, Err(message))
            }
        }
    }
}

impl EarlierSide {
    /// Returns the line ending of the text, unless there is none or it has a single line.
    pub(crate) const fn line_ending(&self) -> Option<LineEnding> {
        match self {
            Self::Text { line_ending, .. } => *line_ending,
            Self::Missing | Self::NotShown(_) | Self::Unreadable { .. } => None,
        }
    }
}

impl From<TextFile> for EarlierText {
    fn from(file: TextFile) -> Self {
        Self::File(file)
    }
}

impl VersionReading {
    /// Creates one that reads the version with `read`.
    pub fn new(read: impl Fn() -> EarlierText + Send + Sync + 'static) -> Self {
        Self(Arc::new(read))
    }

    /// Reads the version.
    pub(crate) fn read(&self) -> EarlierText {
        (self.0)()
    }
}

impl fmt::Debug for VersionReading {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("VersionReading").finish_non_exhaustive()
    }
}

impl SameVersionCheck {
    /// Creates one that asks `is_same` about the path of a file. It answers `None` when that cannot be found out.
    pub fn new(is_same: impl Fn(&Path) -> Option<bool> + Send + Sync + 'static) -> Self {
        Self(Arc::new(is_same))
    }

    /// Returns whether the file at `path` is the same, or `None` when that cannot be found out.
    pub(crate) fn is_same(&self, path: &Path) -> Option<bool> {
        (self.0)(path)
    }
}

impl fmt::Debug for SameVersionCheck {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("SameVersionCheck").finish_non_exhaustive()
    }
}

/// Returns the text of a file that does not exist.
pub(crate) const fn empty_text() -> TextFile {
    TextFile { text: String::new(), encoding: TextEncoding::Utf8, line_ending: None }
}
