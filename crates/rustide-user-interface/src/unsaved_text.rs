//! The [`UnsavedText`] type.

use rustide_text::{LineEnding, TextEncoding, TextSnapshot};
use rustide_workspace::FileFingerprint;

/// What there is to keep of a document with unsaved changes, so that a crash does not take them ([`crate::DocumentView::unsaved_text`]).
#[derive(Debug, Clone)]
pub struct UnsavedText {
    /// The text as it is now.
    pub text: TextSnapshot,
    /// The encoding that saving would write it in.
    pub encoding: TextEncoding,
    /// The kind of line ends that new lines get, or `None` when nothing is known of it.
    pub line_ending: Option<LineEnding>,
    /// The fingerprint of what the file held when the document last read or wrote it, or `None` when it has not or has no file.
    pub disk_content: Option<FileFingerprint>,
}
