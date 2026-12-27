//! The [`EarlierText`] type: what a comparison has at its left, and at its right when that is no document (COMPARE-061 to COMPARE-064).

use std::{fmt, path::Path, sync::Arc, time::SystemTime};

use gpui::SharedString;
use rustide_text::{LineEnding, TextEncoding};
use rustide_workspace::TextFile;

use crate::ReadyText;

/// The most bytes that a version in a comparison has. Whoever reads one for it reads no more, and tells a larger one as [`EarlierText::NotShown`].
pub const MAXIMUM_COMPARED_BYTES: usize = 16 * 1024 * 1024;

/// What the commands of an editor say whose version has no text.
const NO_TEXT: &str = "This version has no text that can be shown.";

/// Answers whether the file at a path is the same as an earlier version, or `None` when that cannot be found out.
type AskWhetherSame = dyn Fn(&Path) -> Option<bool> + Send + Sync;

/// What whoever has read an earlier version of a file found.
#[derive(Debug, Clone)]
pub enum EarlierText {
    /// Its text.
    File(ReadyText),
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
    /// Finds out whether what it is compared with is the same.
    pub check: SameVersionCheck,
}

impl VersionWithoutText {
    /// The reason of a version with more than [`MAXIMUM_COMPARED_BYTES`].
    pub const TOO_LARGE: &str = "Its lines are not compared, because it has more than 16 MiB.";

    /// Returns the reason of a version whose bytes are no text, as `error` says.
    pub fn reason_of_no_text(error: &str) -> String {
        format!("Its lines cannot be compared: {error}.")
    }
}

/// Reads an earlier version again. It blocks, so the comparison calls it on a background thread (AGENTS.md rule 24).
#[derive(Clone)]
pub struct VersionReading(Arc<dyn Fn() -> EarlierText + Send + Sync>);

/// Finds out whether the file, or the version, that a version is compared with holds the same. It blocks, so the comparison calls it on a background thread
/// (AGENTS.md rule 24).
#[derive(Clone)]
pub struct SameVersionCheck(Arc<AskWhetherSame>);

/// What a comparison keeps of a version beside the text, which its editor has.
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
    pub(crate) fn into_side(self) -> (EarlierSide, Result<ReadyText, String>) {
        match self {
            Self::File(file) => {
                let side = EarlierSide::Text { encoding: file.encoding, line_ending: file.first_line_ending };
                (side, Ok(file))
            }
            Self::Missing => (EarlierSide::Missing, Ok(empty_text().into())),
            Self::NotShown(version) => (EarlierSide::NotShown(version), Err(NO_TEXT.to_owned())),
            Self::Unreadable { reason, reading } => {
                let message = reason.to_string();
                (EarlierSide::Unreadable { reason, reading }, Err(message))
            }
        }
    }
}

impl EarlierSide {
    /// Returns whether it has a text to show, be it that of a file that did not exist.
    pub(crate) const fn shows_text(&self) -> bool {
        matches!(self, Self::Text { .. } | Self::Missing)
    }

    /// Returns whether the file did not exist.
    pub(crate) const fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    /// Returns what it is when it is there without a text that is shown.
    pub(crate) const fn not_shown(&self) -> Option<&VersionWithoutText> {
        match self {
            Self::NotShown(version) => Some(version),
            Self::Text { .. } | Self::Missing | Self::Unreadable { .. } => None,
        }
    }

    /// Returns why it could not be read and what reads it again, when it could not.
    pub(crate) const fn unreadable(&self) -> Option<(&SharedString, &VersionReading)> {
        match self {
            Self::Unreadable { reason, reading } => Some((reason, reading)),
            Self::Text { .. } | Self::Missing | Self::NotShown(_) => None,
        }
    }

    /// Returns the encoding of the text, if there is one.
    pub(crate) const fn encoding(&self) -> Option<TextEncoding> {
        match self {
            Self::Text { encoding, .. } => Some(*encoding),
            Self::Missing | Self::NotShown(_) | Self::Unreadable { .. } => None,
        }
    }

    /// Returns how the text was written otherwise than one that is written with `encoding` and `line_ending` (COMPARE-061).
    pub(crate) fn differences_from(&self, (encoding, line_ending): (TextEncoding, LineEnding)) -> Vec<HiddenDifference> {
        let endings = self.line_ending().filter(|earlier| *earlier != line_ending);
        let endings = endings.map(|earlier| HiddenDifference::between("the line endings differ", "the line endings", (earlier.name(), line_ending.name())));
        let encodings = self.encoding().filter(|earlier| *earlier != encoding).map(|earlier| match (earlier, encoding) {
            (TextEncoding::Utf8WithByteOrderMark, TextEncoding::Utf8) => HiddenDifference::of_byte_order_mark("left"),
            (TextEncoding::Utf8, TextEncoding::Utf8WithByteOrderMark) => HiddenDifference::of_byte_order_mark("right"),
            (earlier, now) => HiddenDifference::between("the encoding differs", "the encoding", (earlier.name(), now.name())),
        });
        endings.into_iter().chain(encodings).collect()
    }

    /// Returns the line ending of the text, unless there is none or it has a single line.
    pub(crate) const fn line_ending(&self) -> Option<LineEnding> {
        match self {
            Self::Text { line_ending, .. } => *line_ending,
            Self::Missing | Self::NotShown(_) | Self::Unreadable { .. } => None,
        }
    }
}

/// Something that differs between equal texts and is not shown (COMPARE-061).
#[derive(Debug)]
pub(crate) struct HiddenDifference {
    /// What is said of it when nothing else differs.
    alone: String,
    /// What is said of it among others.
    among_others: String,
}

impl HiddenDifference {
    /// Creates the one between the two names in `names`, that of the left text first, of something that `differs` says alone and `what` among others.
    fn between(differs: &str, what: &str, (left, right): (&str, &str)) -> Self {
        Self { alone: format!("{differs}: {left} and {right}."), among_others: format!("{what}, {left} and {right},") }
    }

    /// Creates the one that only the text on `side` has a byte order mark.
    fn of_byte_order_mark(side: &str) -> Self {
        Self {
            alone: format!("the byte order mark differs: the {side} text has one."),
            among_others: format!("the byte order mark, which the {side} text has,"),
        }
    }

    /// Creates the one of white space at the ends of `line_count` lines.
    pub(crate) fn of_white_space(line_count: usize) -> Self {
        let lines = if line_count == 1 { "1 line".to_owned() } else { format!("{line_count} lines") };
        let what = format!("white space at the start or end of {lines}");
        Self { alone: format!("{what} differs."), among_others: what }
    }

    /// Returns what is said of `differences` after the word "Only", or `None` when there are none.
    pub(crate) fn sentence(differences: &[Self]) -> Option<String> {
        let (last, before) = differences.split_last()?;
        if before.is_empty() {
            return Some(last.alone.clone());
        }
        let before: Vec<&str> = before.iter().map(|difference| difference.among_others.as_str()).collect();
        Some(format!("{} and {} differ.", before.join(" "), last.among_others))
    }
}

impl From<TextFile> for EarlierText {
    /// Makes the text ready for its editor, which takes the longer the longer it is, so whoever reads a version does this where it is read.
    fn from(file: TextFile) -> Self {
        Self::File(file.into())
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
