//! The [`FakeLanguageDocumentWithoutCompletion`] type.

use std::{future::ready, ops::Range};

use rustide_syntax::ClassificationUpdate;
use rustide_text::{ByteOffset, ChangedPlaces, TextSnapshot};

use crate::{LanguageDocument, SemanticClassification};

/// A [`LanguageDocument`] of a language that offers no completion: it implements only what every language document
/// must, classifying nothing, and leaves the completion calls to the trait's defaults.
#[derive(Debug, Default)]
pub struct FakeLanguageDocumentWithoutCompletion;

impl LanguageDocument for FakeLanguageDocumentWithoutCompletion {
    fn update(&mut self, snapshot: &TextSnapshot, changes: Option<ChangedPlaces>) {
        _ = snapshot;
        drop(changes);
    }

    fn classify(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> SemanticClassification {
        _ = snapshot;
        Box::pin(ready(Ok(ClassificationUpdate { range, spans: Vec::new() })))
    }
}
