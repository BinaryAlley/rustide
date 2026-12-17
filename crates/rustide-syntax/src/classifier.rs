//! The [`Classifier`] type.

use crate::DocumentClassifier;

/// The extension point that tells what each piece of a document's text is, so the editor can color it. A language
/// contributes one for its files, through the text editor's language registration.
///
/// The editor asks it for a [`DocumentClassifier`] when it opens a document of the language, and then hands that
/// document classifier each new version of the text in turn. A classifier is shared by every document of its
/// language, across threads.
pub trait Classifier: Send + Sync {
    /// Returns a classifier for one document, with nothing classified yet.
    fn start_document(&self) -> Box<dyn DocumentClassifier>;
}
