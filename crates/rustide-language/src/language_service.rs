//! The [`LanguageService`] type.

use std::path::Path;

use rustide_text::TextSnapshot;

use crate::LanguageDocument;

/// The extension point for a language's services that understand the code, such as the second pass of coloring,
/// which classifies by meaning: what a name refers to, whether a `var` names a type, which operator is user-defined. A
/// language contributes one, beside its [`rustide_syntax::Classifier`], when it has such services; their answers arrive
/// later than the syntax pass's.
///
/// The editor opens a [`LanguageDocument`] for each document of the language it opens, keeps it told of every new
/// version, asks it what the code means, and drops it when the document closes. A language service is shared by every
/// document of its language, across threads; it must not block the thread that calls it.
pub trait LanguageService: Send + Sync {
    /// Starts following the document whose file is at `path` and whose text is `snapshot`.
    fn open_document(&self, path: &Path, snapshot: &TextSnapshot) -> Box<dyn LanguageDocument>;
}
