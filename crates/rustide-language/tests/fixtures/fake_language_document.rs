//! The [`FakeLanguageDocument`] type.

use std::{
    future::{Future, ready},
    ops::Range,
    path::PathBuf,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use parking_lot::Mutex;
use rustide_text::{ByteOffset, ChangedPlaces, TextSnapshot};

use crate::{
    CompletionItemId, CompletionTrigger, FormattingScope, FormattingStyle, FormattingTrigger, GlobalImports, ImportsAction, LanguageDocument,
    LanguageServiceError, PendingCallInformation, PendingCallers, PendingCommit, PendingCompletion, PendingDescription, PendingDiagnostics, PendingFormatting,
    PendingHighlights, PendingInformation, PendingInheritanceMargin, PendingOrganizedImports, PendingQuickActionChanges, PendingQuickActions,
    PendingReferenceCount, PendingRename, PendingRenamePlaces, PendingSymbolLocations, QuickActionId, QuickActionListId, ReferenceSearch, RenameTarget,
    SemanticClassification, SymbolRelation,
    fixtures::{
        FakeReferenceSearch,
        fake_language_service::{
            FakeCall, FakeCallKind, FakeCallRequest, FakeCallersRequest, FakeClassifyRequest, FakeCommitRequest, FakeCompleteRequest, FakeCountRequest, FakeFormatRequest,
            FakeHighlightRequest, FakeInformationRequest, FakeInheritanceRequest, FakeInputCompletion, FakeLanguageServiceShared, FakeOrganizeRequest,
            FakeQuickActionChangesRequest, FakeQuickActionsRequest, FakeRenamePlacesRequest, FakeRenameRequest, FakeSymbolLocationRequest,
        },
    },
};

/// The [`LanguageDocument`] a [`crate::fixtures::FakeLanguageService`] opens: it records what it is given, answers
/// as its service was told to, and marks itself closed when dropped.
#[derive(Debug)]
pub struct FakeLanguageDocument {
    /// The answers and the records, shared with the service that opened it.
    shared: Arc<Mutex<FakeLanguageServiceShared>>,
    /// The number of this document among those its service opened.
    document: usize,
}

impl FakeLanguageDocument {
    /// Creates the document numbered `document`, which answers and records through `shared`.
    pub(crate) const fn new(shared: Arc<Mutex<FakeLanguageServiceShared>>, document: usize) -> Self {
        Self { shared, document }
    }
}

impl Drop for FakeLanguageDocument {
    fn drop(&mut self) {
        if let Some(found) = self.shared.lock().documents.get_mut(self.document) {
            found.is_closed = true;
        }
    }
}

impl LanguageDocument for FakeLanguageDocument {
    fn update(&mut self, snapshot: &TextSnapshot, changes: Option<ChangedPlaces>) {
        if let Some(found) = self.shared.lock().documents.get_mut(self.document) {
            found.updates.push((snapshot.clone(), changes));
        }
    }

    fn classify(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> SemanticClassification {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::Classify)).then(|| Ok(shared.words_in(snapshot, range.clone())));
        let call = shared.classify_calls.len();
        shared.classify_calls.push(FakeCall::new(self.document, FakeClassifyRequest { snapshot: snapshot.clone(), range }, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::classify_calls_mut, call })
    }

    fn service_run(&self) -> u64 {
        self.shared.lock().run
    }

    fn count_references(&mut self, snapshot: &TextSnapshot, name: ByteOffset, limit: u32) -> PendingReferenceCount {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::Count)).then(|| Ok(shared.count_of(snapshot, name)));
        let call = shared.count_calls.len();
        shared.count_calls.push(FakeCall::new(self.document, FakeCountRequest { snapshot: snapshot.clone(), name, limit }, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::count_calls_mut, call })
    }

    fn find_callers(&mut self, snapshot: &TextSnapshot, name: ByteOffset, projects: &[PathBuf]) -> PendingCallers {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::Callers)).then(|| Ok(shared.callers_of(snapshot, name)));
        let call = shared.caller_calls.len();
        let request = FakeCallersRequest { snapshot: snapshot.clone(), name, projects: projects.to_vec() };
        shared.caller_calls.push(FakeCall::new(self.document, request, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::caller_calls_mut, call })
    }

    fn inheritance_margin(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>, global_imports: GlobalImports) -> PendingInheritanceMargin {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::InheritanceMargin)).then(|| Ok(shared.inheritance_of(snapshot, range.clone(), global_imports)));
        let call = shared.inheritance_calls.len();
        shared.inheritance_calls.push(FakeCall::new(self.document, FakeInheritanceRequest { snapshot: snapshot.clone(), range, global_imports }, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::inheritance_calls_mut, call })
    }

    fn highlight_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingHighlights {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::Highlight)).then(|| Ok(shared.highlights_of(snapshot, position)));
        let call = shared.highlight_calls.len();
        shared.highlight_calls.push(FakeCall::new(self.document, FakeHighlightRequest { snapshot: snapshot.clone(), position }, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::highlight_calls_mut, call })
    }

    fn describe_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingInformation {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::DescribeSymbol)).then(|| Ok(shared.information_at(position)));
        let call = shared.information_calls.len();
        shared.information_calls.push(FakeCall::new(self.document, FakeInformationRequest { snapshot: snapshot.clone(), position }, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::information_calls_mut, call })
    }

    fn describe_call(&mut self, snapshot: &TextSnapshot, caret: ByteOffset, typed: Option<char>) -> PendingCallInformation {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::DescribeCall)).then(|| Ok(shared.call_at(snapshot, caret)));
        let call = shared.call_calls.len();
        shared.call_calls.push(FakeCall::new(self.document, FakeCallRequest { snapshot: snapshot.clone(), caret, typed }, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::call_calls_mut, call })
    }

    fn find_diagnostics(&mut self, snapshot: &TextSnapshot) -> PendingDiagnostics {
        let mut found = self.shared.lock().diagnostics.clone();
        found.diagnostics.retain(|diagnostic| diagnostic.range.end <= snapshot.length());
        Box::pin(ready(Ok(found)))
    }

    fn has_formatter(&self) -> bool {
        self.shared.lock().triggers.is_some()
    }

    fn formats_after(&self, trigger: FormattingTrigger) -> bool {
        self.shared.lock().triggers.as_ref().is_some_and(|triggers| triggers.contains(&trigger))
    }

    fn format(&mut self, snapshot: &TextSnapshot, scope: FormattingScope, style: FormattingStyle) -> PendingFormatting {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::Format)).then(|| Ok(shared.formatted(snapshot)));
        let call = shared.format_calls.len();
        shared.format_calls.push(FakeCall::new(self.document, FakeFormatRequest { snapshot: snapshot.clone(), scope, style }, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::format_calls_mut, call })
    }

    fn organizes_imports(&self) -> bool {
        self.shared.lock().organizes_imports
    }

    fn organize_imports(&mut self, snapshot: &TextSnapshot, action: ImportsAction) -> PendingOrganizedImports {
        let mut shared = self.shared.lock();
        let call = shared.organize_calls.len();
        shared.organize_calls.push(FakeCall::new(self.document, FakeOrganizeRequest { snapshot: snapshot.clone(), action }, None));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::organize_calls_mut, call })
    }

    fn has_quick_actions(&self) -> bool {
        self.shared.lock().quick_actions.is_some()
    }

    fn find_quick_actions(&mut self, snapshot: &TextSnapshot, selection: Range<ByteOffset>) -> PendingQuickActions {
        let mut shared = self.shared.lock();
        let call = shared.quick_action_calls.len();
        let answer = (!shared.is_held(FakeCallKind::QuickActions)).then(|| Ok(shared.quick_action_list(snapshot, call)));
        shared.quick_action_calls.push(FakeCall::new(self.document, FakeQuickActionsRequest { snapshot: snapshot.clone(), selection }, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::quick_action_calls_mut, call })
    }

    fn quick_action_changes(&mut self, snapshot: &TextSnapshot, list: QuickActionListId, action: QuickActionId) -> PendingQuickActionChanges {
        let mut shared = self.shared.lock();
        let call = shared.quick_action_changes_calls.len();
        let request = FakeQuickActionChangesRequest { snapshot: snapshot.clone(), list, action };
        shared.quick_action_changes_calls.push(FakeCall::new(self.document, request, None));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::quick_action_changes_calls_mut, call })
    }

    fn can_rename(&self) -> bool {
        self.shared.lock().can_rename
    }

    fn find_rename_places(&mut self, snapshot: &TextSnapshot, target: RenameTarget) -> PendingRenamePlaces {
        let mut shared = self.shared.lock();
        let call = shared.rename_places_calls.len();
        shared.rename_places_calls.push(FakeCall::new(self.document, FakeRenamePlacesRequest { snapshot: snapshot.clone(), target }, None));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::rename_places_calls_mut, call })
    }

    fn rename(&mut self, snapshot: &TextSnapshot, target: RenameTarget, new_name: &str) -> PendingRename {
        let mut shared = self.shared.lock();
        let call = shared.rename_calls.len();
        let request = FakeRenameRequest { snapshot: snapshot.clone(), target, new_name: new_name.to_owned() };
        shared.rename_calls.push(FakeCall::new(self.document, request, None));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::rename_calls_mut, call })
    }

    fn find_symbol_locations(&mut self, snapshot: &TextSnapshot, position: ByteOffset, relation: SymbolRelation) -> PendingSymbolLocations {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::SymbolLocations)).then(|| Ok(shared.symbol_locations_for(relation)));
        let call = shared.symbol_location_calls.len();
        shared.symbol_location_calls.push(FakeCall::new(self.document, FakeSymbolLocationRequest { snapshot: snapshot.clone(), position, relation }, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::symbol_location_calls_mut, call })
    }

    fn find_references(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> Box<dyn ReferenceSearch> {
        let call = self.shared.lock().begin_reference_search(self.document, snapshot, position);
        Box::new(FakeReferenceSearch::new(Arc::clone(&self.shared), call))
    }

    fn complete(&mut self, snapshot: &TextSnapshot, caret: ByteOffset, trigger: CompletionTrigger) -> PendingCompletion {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::Complete)).then(|| shared.offered_list(snapshot, caret));
        if let Some(Some(list)) = &answer {
            shared.remember_list(self.document, list);
        }
        let call = shared.completion_calls.len();
        let request = FakeCompleteRequest { snapshot: snapshot.clone(), caret, trigger };
        shared.completion_calls.push(FakeCall::new(self.document, request, answer.map(Ok)));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::completion_calls_mut, call })
    }

    fn complete_input(
        &mut self,
        snapshot: &TextSnapshot,
        place: ByteOffset,
        input: &TextSnapshot,
        caret: ByteOffset,
        trigger: CompletionTrigger,
    ) -> PendingCompletion {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::CompleteInput)).then(|| shared.offered_list(input, caret));
        if let Some(Some(list)) = &answer {
            shared.remember_input_list(self.document, list);
        }
        let call = shared.input_completion_calls.len();
        let request = FakeInputCompletion { snapshot: snapshot.clone(), place, input: input.clone(), caret, trigger };
        shared.input_completion_calls.push(FakeCall::new(self.document, request, answer.map(Ok)));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::input_completion_calls_mut, call })
    }

    fn describe_completion(&mut self, item: CompletionItemId) -> PendingDescription {
        let mut shared = self.shared.lock();
        let answer = (!shared.is_held(FakeCallKind::Describe)).then(|| shared.description_of(self.document, item));
        let call = shared.description_calls.len();
        shared.description_calls.push(FakeCall::new(self.document, item, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::description_calls_mut, call })
    }

    fn commit_completion(&mut self, snapshot: &TextSnapshot, item: CompletionItemId, commit_character: Option<char>) -> PendingCommit {
        let mut shared = self.shared.lock();
        let request = FakeCommitRequest { snapshot: snapshot.clone(), item, list: shared.latest_list(self.document), commit_character };
        let answer = (!shared.is_held(FakeCallKind::Commit)).then(|| shared.commit_of(&request));
        let call = shared.commit_calls.len();
        shared.commit_calls.push(FakeCall::new(self.document, request, answer));
        Box::pin(FakeAnswer { shared: Arc::clone(&self.shared), calls: FakeLanguageServiceShared::commit_calls_mut, call })
    }
}

/// Returns the calls of one kind of a [`FakeLanguageServiceShared`].
type CallsOfOneKind<Request, Answer> = fn(&mut FakeLanguageServiceShared) -> &mut Vec<FakeCall<Request, Answer>>;

/// The future of one call of a [`FakeLanguageDocument`], of any kind: ready once the call has an answer, and recording
/// whether it gave it or was dropped.
struct FakeAnswer<Request, Answer> {
    /// The records, where the call's answer arrives.
    shared: Arc<Mutex<FakeLanguageServiceShared>>,
    /// Finds the calls of the call's kind in the records.
    calls: CallsOfOneKind<Request, Answer>,
    /// The number of the call among those of its kind.
    call: usize,
}

impl<Request, Answer> Drop for FakeAnswer<Request, Answer> {
    fn drop(&mut self) {
        let mut shared = self.shared.lock();
        if let Some(found) = (self.calls)(&mut shared).get_mut(self.call) {
            found.is_dropped = true;
        }
    }
}

impl<Request, Answer> Future for FakeAnswer<Request, Answer> {
    type Output = Result<Answer, LanguageServiceError>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut shared = self.shared.lock();
        let Some(found) = (self.calls)(&mut shared).get_mut(self.call) else {
            return Poll::Ready(Err(LanguageServiceError::Outdated));
        };
        if let Some(answer) = found.answer.take() {
            found.is_delivered = true;
            return Poll::Ready(answer);
        }
        found.waker = Some(context.waker().clone());
        Poll::Pending
    }
}
