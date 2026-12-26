//! The [`SharedLanguageDocument`] type.

use std::{
    future::ready,
    ops::Range,
    sync::{Arc, Weak},
};

use parking_lot::Mutex;
use rustide_language::{
    EndedReferenceSearch, FormattingScope, FormattingStyle, FormattingTrigger, GlobalImports, LanguageDocument, LanguageServiceError, PendingDiagnostics,
    PendingFormatting, PendingHighlights, PendingInformation, PendingInheritanceMargin, PendingSymbolLocations, PendingUnnecessaryCode, ReferenceSearch,
    SemanticClassification, SymbolRelation,
};
use rustide_text::{ByteOffset, TextChange, TextSnapshot};

/// A language service's view of a document, which the editor of the document owns and through which editors embedded elsewhere ask about the same file
/// (PEEK-006), so that the language service sees one document per file.
///
/// The owner tells the document about the text. A follower shows the same text in a model of its own, whose versions count differently, so it asks about the
/// text that the owner gave last; the answers are about its own text all the same. A follower's request fails as outdated when the owner is gone or the texts
/// differ in length, and its text follows the owner's before it asks again.
pub(crate) struct SharedLanguageDocument {
    /// What this one is to the document.
    role: DocumentRole,
}

/// What a [`SharedLanguageDocument`] is to its document.
enum DocumentRole {
    /// The one that keeps the document open and tells it about the text.
    Owner(Arc<Mutex<GivenDocument>>),
    /// One that asks about the text that the owner gave.
    Follower {
        /// The document.
        document: Weak<Mutex<GivenDocument>>,
        /// A clone of the document's `waiting` while this follower waits for what only the owner asks.
        waiting: Option<Arc<()>>,
    },
}

/// A language document with the text that it was given last.
struct GivenDocument {
    /// The document.
    document: Box<dyn LanguageDocument>,
    /// The text that it was given last.
    given: TextSnapshot,
    /// Counts the followers that wait for what only the owner asks: each of them has a clone, which goes with it.
    waiting: Arc<()>,
}

impl SharedLanguageDocument {
    /// Returns the owner of `document`, which was opened with the text `given`.
    pub(crate) fn owning(document: Box<dyn LanguageDocument>, given: TextSnapshot) -> Self {
        Self { role: DocumentRole::Owner(Arc::new(Mutex::new(GivenDocument { document, given, waiting: Arc::default() }))) }
    }

    /// Returns a follower of the same document.
    pub(crate) fn follower(&self) -> Self {
        let document = match &self.role {
            DocumentRole::Owner(document) => Arc::downgrade(document),
            DocumentRole::Follower { document, .. } => Weak::clone(document),
        };
        Self { role: DocumentRole::Follower { document, waiting: None } }
    }

    /// Returns whether this one asks through the document of another editor.
    pub(crate) const fn is_follower(&self) -> bool {
        matches!(self.role, DocumentRole::Follower { .. })
    }

    /// Notes whether this follower waits for what only the owner asks, about the whole text (DIAG-012). An owner waits for nobody.
    pub(crate) fn set_waiting(&mut self, is_waiting: bool) {
        if let DocumentRole::Follower { document, waiting } = &mut self.role {
            *waiting = document.upgrade().filter(|_| is_waiting).map(|shared| Arc::clone(&shared.lock().waiting));
        }
    }

    /// Returns whether a follower waits for what only this owner asks.
    pub(crate) fn has_waiting_followers(&self) -> bool {
        match &self.role {
            DocumentRole::Owner(shared) => Arc::strong_count(&shared.lock().waiting) > 1,
            DocumentRole::Follower { .. } => false,
        }
    }

    /// Asks the document with `ask`, about `snapshot` as the owner and about the text that the owner gave last as a follower, or returns `None` for a follower
    /// whose owner is gone or has a text of another length.
    fn ask<T>(&self, snapshot: &TextSnapshot, ask: impl FnOnce(&mut dyn LanguageDocument, &TextSnapshot) -> T) -> Option<T> {
        match &self.role {
            DocumentRole::Owner(shared) => Some(ask(shared.lock().document.as_mut(), snapshot)),
            DocumentRole::Follower { document: shared, .. } => {
                let shared = shared.upgrade()?;
                let mut shared = shared.lock();
                let given = shared.given.clone();
                (given.length() == snapshot.length()).then(|| ask(shared.document.as_mut(), &given))
            }
        }
    }
}

impl LanguageDocument for SharedLanguageDocument {
    fn update(&mut self, snapshot: &TextSnapshot, change: Option<TextChange>) {
        if let DocumentRole::Owner(shared) = &self.role {
            let mut shared = shared.lock();
            shared.document.update(snapshot, change);
            shared.given = snapshot.clone();
        }
    }

    fn classify(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> SemanticClassification {
        self.ask(snapshot, |document, text| document.classify(text, range)).unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn service_run(&self) -> u64 {
        match &self.role {
            DocumentRole::Owner(shared) => shared.lock().document.service_run(),
            DocumentRole::Follower { document: shared, .. } => shared.upgrade().map_or(0, |shared| shared.lock().document.service_run()),
        }
    }

    fn complete(&mut self, snapshot: &TextSnapshot, caret: ByteOffset, trigger: rustide_language::CompletionTrigger) -> rustide_language::PendingCompletion {
        match &self.role {
            DocumentRole::Owner(shared) => shared.lock().document.complete(snapshot, caret, trigger),
            // The list belongs to the owner's text and caret, and a follower changes no text.
            DocumentRole::Follower { .. } => Box::pin(ready(Ok(None))),
        }
    }

    fn complete_input(
        &mut self,
        snapshot: &TextSnapshot,
        place: ByteOffset,
        input: &TextSnapshot,
        caret: ByteOffset,
        trigger: rustide_language::CompletionTrigger,
    ) -> rustide_language::PendingCompletion {
        // The list belongs to the input, so whoever shows the text of the document can ask for it.
        self.ask(snapshot, |document, text| document.complete_input(text, place, input, caret, trigger))
            .unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn count_references(&mut self, snapshot: &TextSnapshot, name: ByteOffset, limit: u32) -> rustide_language::PendingReferenceCount {
        self.ask(snapshot, |document, text| document.count_references(text, name, limit))
            .unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn highlight_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingHighlights {
        self.ask(snapshot, |document, text| document.highlight_symbol(text, position)).unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn describe_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingInformation {
        self.ask(snapshot, |document, text| document.describe_symbol(text, position)).unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn inheritance_margin(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>, global_imports: GlobalImports) -> PendingInheritanceMargin {
        self.ask(snapshot, |document, text| document.inheritance_margin(text, range, global_imports))
            .unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn find_symbol_locations(&mut self, snapshot: &TextSnapshot, position: ByteOffset, relation: SymbolRelation) -> PendingSymbolLocations {
        self.ask(snapshot, |document, text| document.find_symbol_locations(text, position, relation))
            .unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn find_references(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> Box<dyn ReferenceSearch> {
        self.ask(snapshot, |document, text| document.find_references(text, position))
            .unwrap_or_else(|| Box::new(EndedReferenceSearch::failed(LanguageServiceError::Outdated)))
    }

    fn find_unnecessary_code(&mut self, snapshot: &TextSnapshot) -> PendingUnnecessaryCode {
        self.ask(snapshot, |document, text| document.find_unnecessary_code(text)).unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn find_diagnostics(&mut self, snapshot: &TextSnapshot) -> PendingDiagnostics {
        self.ask(snapshot, |document, text| document.find_diagnostics(text)).unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn has_formatter(&self) -> bool {
        match &self.role {
            DocumentRole::Owner(shared) => shared.lock().document.has_formatter(),
            // A follower changes no text.
            DocumentRole::Follower { .. } => false,
        }
    }

    fn formats_after(&self, trigger: FormattingTrigger) -> bool {
        match &self.role {
            DocumentRole::Owner(shared) => shared.lock().document.formats_after(trigger),
            DocumentRole::Follower { .. } => false,
        }
    }

    fn format(&mut self, snapshot: &TextSnapshot, scope: FormattingScope, style: FormattingStyle) -> PendingFormatting {
        match &self.role {
            DocumentRole::Owner(shared) => shared.lock().document.format(snapshot, scope, style),
            DocumentRole::Follower { .. } => Box::pin(ready(Err(LanguageServiceError::Outdated))),
        }
    }

    fn describe_completion(&mut self, item: rustide_language::CompletionItemId) -> rustide_language::PendingDescription {
        match &self.role {
            DocumentRole::Owner(shared) => shared.lock().document.describe_completion(item),
            DocumentRole::Follower { .. } => Box::pin(ready(Err(LanguageServiceError::Outdated))),
        }
    }

    fn commit_completion(
        &mut self,
        snapshot: &TextSnapshot,
        item: rustide_language::CompletionItemId,
        commit_character: Option<char>,
    ) -> rustide_language::PendingCommit {
        match &self.role {
            DocumentRole::Owner(shared) => shared.lock().document.commit_completion(snapshot, item, commit_character),
            DocumentRole::Follower { .. } => Box::pin(ready(Err(LanguageServiceError::Outdated))),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/shared_language_document.rs"]
mod tests;
