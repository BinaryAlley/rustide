//! The [`SharedLanguageDocument`] type.

use std::{
    future::ready,
    ops::Range,
    path::PathBuf,
    sync::{Arc, Weak},
};

use parking_lot::Mutex;
use rustide_language::{
    CompletionCommit, CompletionList, EndedReferenceSearch, FormattedCode, FormattingScope, FormattingStyle, FormattingTrigger, GlobalImports, ImportsAction,
    LanguageDocument, LanguageServiceError, OrganizedImports, PendingCallInformation, PendingCallers, PendingDiagnostics, PendingFormatting, PendingHighlights,
    PendingInformation, PendingInheritanceMargin, PendingOrganizedImports, PendingQuickActionChanges, PendingQuickActions, PendingRename, PendingRenamePlaces,
    PendingSymbolLocations, PendingUnnecessaryCode, QuickActionId, QuickActionList, QuickActionListId, ReferenceSearch, RenameTarget, SemanticClassification,
    SymbolRelation,
};
use rustide_text::{ByteOffset, ChangedPlaces, TextSnapshot, TextVersion};

/// A language service's view of a document, which the editor of the document owns and through which editors embedded elsewhere ask about the same file
/// (PEEK-006), so that the language service sees one document per file.
///
/// The owner tells the document about the text. A follower shows the same text in a model of its own, whose versions count differently, so it asks about the
/// text that the owner gave last; the answers are about its own text all the same. A follower's request fails as outdated when the owner is gone or the texts
/// differ in length, and its text follows the owner's before it asks again.
///
/// An embedded editor changes no text, so its follower gives no completions and no formatting. The right side of a comparison is a second view in which the
/// document is edited (COMPARE-049), and its follower does ([`Self::for_editing`]): it turns the versions in these answers into those of its own text.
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
        /// What it needs to edit the text, unless it only shows it.
        editing: Option<FollowerEditing>,
    },
}

/// What a follower knows that edits the text.
#[derive(Default)]
struct FollowerEditing {
    /// The text that a completion list was asked for last: the follower's version of it, and the one that the owner gave.
    listed: Option<(TextVersion, TextSnapshot)>,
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
        Self { role: DocumentRole::Follower { document, waiting: None, editing: None } }
    }

    /// Lets this follower ask for what changes the text too. An owner can anyway.
    #[must_use]
    pub(crate) fn for_editing(mut self) -> Self {
        if let DocumentRole::Follower { editing, .. } = &mut self.role {
            *editing = Some(FollowerEditing::default());
        }
        self
    }

    /// Returns whether this one asks through the document of another editor.
    pub(crate) const fn is_follower(&self) -> bool {
        matches!(self.role, DocumentRole::Follower { .. })
    }

    /// Notes whether this follower waits for what only the owner asks, about the whole text (DIAG-012). An owner waits for nobody.
    pub(crate) fn set_waiting(&mut self, is_waiting: bool) {
        if let DocumentRole::Follower { document, waiting, .. } = &mut self.role {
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

    /// Returns the document when this one may ask for what changes the text: the owner, or a follower that edits it.
    fn editable(&self) -> Option<Arc<Mutex<GivenDocument>>> {
        match &self.role {
            DocumentRole::Owner(shared) => Some(Arc::clone(shared)),
            DocumentRole::Follower { document, editing, .. } => editing.as_ref().and_then(|_| document.upgrade()),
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
    fn update(&mut self, snapshot: &TextSnapshot, changes: Option<ChangedPlaces>) {
        if let DocumentRole::Owner(shared) = &self.role {
            let mut shared = shared.lock();
            shared.document.update(snapshot, changes);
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
            // The list belongs to a text that is edited and its caret.
            DocumentRole::Follower { editing: None, .. } => Box::pin(ready(Ok(None))),
            DocumentRole::Follower { .. } => {
                let own_version = snapshot.version();
                let asked = self.ask(snapshot, |document, text| (text.clone(), document.complete(text, caret, trigger)));
                let Some((given, pending)) = asked else { return Box::pin(ready(Err(LanguageServiceError::Outdated))) };
                let given_version = given.version();
                if let DocumentRole::Follower { editing: Some(editing), .. } = &mut self.role {
                    editing.listed = Some((own_version, given));
                }
                Box::pin(async move {
                    let list = pending.await?.filter(|list| list.version == given_version);
                    Ok(list.map(|current| CompletionList { version: own_version, ..current }))
                })
            }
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

    fn find_callers(&mut self, snapshot: &TextSnapshot, name: ByteOffset, projects: &[PathBuf]) -> PendingCallers {
        self.ask(snapshot, |document, text| document.find_callers(text, name, projects)).unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn highlight_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingHighlights {
        self.ask(snapshot, |document, text| document.highlight_symbol(text, position)).unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn describe_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingInformation {
        self.ask(snapshot, |document, text| document.describe_symbol(text, position)).unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn describe_call(&mut self, snapshot: &TextSnapshot, caret: ByteOffset, typed: Option<char>) -> PendingCallInformation {
        self.ask(snapshot, |document, text| document.describe_call(text, caret, typed)).unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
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
        self.editable().is_some_and(|shared| shared.lock().document.has_formatter())
    }

    fn formats_after(&self, trigger: FormattingTrigger) -> bool {
        self.editable().is_some_and(|shared| shared.lock().document.formats_after(trigger))
    }

    fn format(&mut self, snapshot: &TextSnapshot, scope: FormattingScope, style: FormattingStyle) -> PendingFormatting {
        match &self.role {
            DocumentRole::Owner(shared) => shared.lock().document.format(snapshot, scope, style),
            DocumentRole::Follower { editing: None, .. } => Box::pin(ready(Err(LanguageServiceError::Outdated))),
            DocumentRole::Follower { .. } => {
                let own_version = snapshot.version();
                let asked = self.ask(snapshot, |document, text| (text.version(), document.format(text, scope, style)));
                let Some((given_version, pending)) = asked else { return Box::pin(ready(Err(LanguageServiceError::Outdated))) };
                Box::pin(async move {
                    let code = pending.await?;
                    // An answer for another text stays one, whatever its version is called here.
                    if code.version == given_version { Ok(FormattedCode { version: own_version, ..code }) } else { Err(LanguageServiceError::Outdated) }
                })
            }
        }
    }

    fn organizes_imports(&self) -> bool {
        self.editable().is_some_and(|shared| shared.lock().document.organizes_imports())
    }

    fn organize_imports(&mut self, snapshot: &TextSnapshot, action: ImportsAction) -> PendingOrganizedImports {
        let own_version = snapshot.version();
        let asked = self.editable().and_then(|_| self.ask(snapshot, |document, text| (text.version(), document.organize_imports(text, action))));
        let Some((given_version, pending)) = asked else { return Box::pin(ready(Err(LanguageServiceError::Outdated))) };
        Box::pin(async move {
            let OrganizedImports { code, report } = pending.await?;
            // An answer for another text stays one, whatever its version is called here.
            if code.version == given_version {
                Ok(OrganizedImports { code: FormattedCode { version: own_version, ..code }, report })
            } else {
                Err(LanguageServiceError::Outdated)
            }
        })
    }

    fn has_quick_actions(&self) -> bool {
        self.editable().is_some_and(|shared| shared.lock().document.has_quick_actions())
    }

    fn find_quick_actions(&mut self, snapshot: &TextSnapshot, selection: Range<ByteOffset>) -> PendingQuickActions {
        let own_version = snapshot.version();
        let asked = self.editable().and_then(|_| self.ask(snapshot, |document, text| (text.version(), document.find_quick_actions(text, selection))));
        let Some((given_version, pending)) = asked else { return Box::pin(ready(Err(LanguageServiceError::Outdated))) };
        Box::pin(async move {
            let list = pending.await?;
            if list.version == given_version { Ok(QuickActionList { version: own_version, ..list }) } else { Err(LanguageServiceError::Outdated) }
        })
    }

    fn quick_action_changes(&mut self, snapshot: &TextSnapshot, list: QuickActionListId, action: QuickActionId) -> PendingQuickActionChanges {
        self.editable()
            .and_then(|_| self.ask(snapshot, |document, text| document.quick_action_changes(text, list, action)))
            .unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn can_rename(&self) -> bool {
        self.editable().is_some_and(|shared| shared.lock().document.can_rename())
    }

    fn find_rename_places(&mut self, snapshot: &TextSnapshot, target: RenameTarget) -> PendingRenamePlaces {
        self.editable()
            .and_then(|_| self.ask(snapshot, |document, text| document.find_rename_places(text, target)))
            .unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn rename(&mut self, snapshot: &TextSnapshot, target: RenameTarget, new_name: &str) -> PendingRename {
        self.editable()
            .and_then(|_| self.ask(snapshot, |document, text| document.rename(text, target, new_name)))
            .unwrap_or_else(|| Box::pin(ready(Err(LanguageServiceError::Outdated))))
    }

    fn describe_completion(&mut self, item: rustide_language::CompletionItemId) -> rustide_language::PendingDescription {
        match self.editable() {
            Some(shared) => shared.lock().document.describe_completion(item),
            None => Box::pin(ready(Err(LanguageServiceError::Outdated))),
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
            DocumentRole::Follower { document, editing, .. } => {
                // The item belongs to the text that its list was asked for, which the owner knows by another version.
                let own_version = snapshot.version();
                let listed = editing.as_ref().and_then(|known| known.listed.as_ref()).filter(|(version, _)| *version == own_version);
                let Some((shared, (_, given))) = document.upgrade().zip(listed) else { return Box::pin(ready(Err(LanguageServiceError::Outdated))) };
                let given_version = given.version();
                let pending = shared.lock().document.commit_completion(given, item, commit_character);
                Box::pin(async move {
                    let commit = pending.await?;
                    if commit.version == given_version { Ok(CompletionCommit { version: own_version, ..commit }) } else { Err(LanguageServiceError::Outdated) }
                })
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/shared_language_document.rs"]
mod tests;
