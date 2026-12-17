//! The [`DocumentClassifier`] type.

use rustide_text::{TextChange, TextSnapshot};

use crate::ClassificationUpdate;

/// Classifies one document's text, version after version, keeping whatever it needs between versions (such as a
/// syntax tree) so that a small edit costs little.
///
/// The editor calls [`DocumentClassifier::classify`] on a background thread, never on the user interface thread, and
/// never twice at once for one document. The first call, and any call with no `change`, gets the whole text; each
/// later call gets the next text the editor has, with `change` saying how it differs from the text of the previous
/// call. The editor keeps the classifications of everything outside the returned update's range, moved along with the
/// edits, so an update must cover at least the text whose classification may have changed: the changed range itself,
/// and anything the change affects elsewhere (for example the rest of the file after an opened block comment).
pub trait DocumentClassifier: Send {
    /// Classifies `snapshot`, which differs from the text of the previous call as `change` says, or is the first text
    /// when `change` is `None`, and returns what changed.
    fn classify(&mut self, snapshot: &TextSnapshot, change: Option<TextChange>) -> ClassificationUpdate;
}
