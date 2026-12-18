//! The [`SemanticDocument`] type.

use std::{future::Future, ops::Range, pin::Pin};

use rustide_text::{ByteOffset, TextChange, TextSnapshot};

use crate::{ClassificationUpdate, SemanticError};

/// The answer to [`SemanticDocument::classify`], which arrives later. Dropping it before it is ready cancels the
/// request.
pub type SemanticClassification = Pin<Box<dyn Future<Output = Result<ClassificationUpdate, SemanticError>> + Send>>;

/// One open document, as a [`crate::SemanticClassifier`] follows it. Dropping it tells the language service that the
/// document was closed.
pub trait SemanticDocument: Send {
    /// Tells that the document's text is now `snapshot`, made by `change` from the version given before (to
    /// [`crate::SemanticClassifier::open_document`] or to the last call), or by edits that are not known when `change`
    /// is `None`. Versions are given in order, each once.
    fn update(&mut self, snapshot: &TextSnapshot, change: Option<TextChange>);

    /// Classifies `range` of `snapshot`, the version last given. The update the answer brings is for that version: its
    /// range covers `range`, and its spans are in order, do not overlap, and lie inside it. Text no span covers has no
    /// semantic classification, so the syntax pass's colors show there.
    ///
    /// The request runs while the returned future is kept; it does not need to be polled on any particular thread.
    fn classify(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> SemanticClassification;
}
