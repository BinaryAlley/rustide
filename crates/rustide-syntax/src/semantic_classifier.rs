//! The [`SemanticClassifier`] type.

use std::path::Path;

use rustide_text::TextSnapshot;

use crate::SemanticDocument;

/// The extension point for the second pass of coloring, which classifies by meaning: what a name refers to, whether a
/// `var` names a type, which operator is user-defined. A language contributes one, beside its [`crate::Classifier`],
/// when a language service can tell meaning; its answers arrive later than the syntax pass's and color over them.
///
/// The editor opens a [`SemanticDocument`] for each document of the language it opens, keeps it told of every new
/// version, asks it to classify ranges, and drops it when the document closes. A semantic classifier is shared by every
/// document of its language, across threads; it must not block the thread that calls it.
pub trait SemanticClassifier: Send + Sync {
    /// Starts following the document whose file is at `path` and whose text is `snapshot`.
    fn open_document(&self, path: &Path, snapshot: &TextSnapshot) -> Box<dyn SemanticDocument>;
}
