//! The [`FakeLanguageService`] type.

use std::{
    iter::{once, repeat},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    task::Waker,
};

use parking_lot::Mutex;
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, ChangedPlaces, TextEdit, TextSnapshot};

use crate::{
    CallInformation, CallingMethod, CompletionCommit, CompletionDescription, CompletionInsertion, CompletionItem, CompletionItemId, CompletionList, CompletionTrigger,
    DescriptionPart, DocumentDiagnostics, FormattedCode, FormattingScope, FormattingStyle, FormattingTrigger, GlobalImports, ImportsAction,
    InheritanceMarginItem, InheritanceRelationship, LanguageDocument, LanguageService, LanguageServiceError, OrganizedImports, QuickAction, QuickActionChanges,
    QuickActionId, QuickActionList, QuickActionListId, ReferenceCount, ReferenceSearchStep, RenameChanges, RenamePlaces, RenameTarget, SymbolHighlight,
    SymbolHighlightKind, SymbolInformation, SymbolLocation, SymbolLocations, SymbolRelation,
    fixtures::{FakeLanguageDocument, fake_reference_search::FakeReferenceSearchCall},
};

/// A [`LanguageService`] that records every document it opened, every version and change each document was given,
/// every call each document received (classify, count, highlight, describe symbol, complete, describe and commit) and whether each was cancelled, and
/// whether each document was closed.
///
/// Documents are numbered from 0 in the order they were opened. Calls are numbered from 0 in the order they came, for
/// each kind of call on its own, across every document of the service.
///
/// By default it answers every call at once:
/// - a classify call gives every occurrence of the words the test chooses, inside the asked range, the classification chosen for it;
/// - a complete call answers no list, until the test offers items with [`FakeLanguageService::offer_completions`]; then it answers a list of those items for
///   the version asked for, whose span is the word around the caret (the letters, digits and underscores before and after it). The list answered last for a
///   document is that document's latest list;
/// - a describe call gives the description the test chose for the item with [`FakeLanguageService::describe_item`], or else the item's display text of the
///   document's latest list as plain text, or else fails;
/// - a commit call gives the edits the test chose for the item with [`FakeLanguageService::commit_item`], for the version asked for, or else replaces the word
///   that starts where the latest list's span started with the item's insertion text (its display text for a complex item), or else fails. Like the language
///   host, it takes the list that was the latest when the call was made, and refuses another version than that of this list, or an item that this list does not
///   have, as outdated (COMPLETION-183). Only a document that never had a list gives the chosen edits for any version.
///
/// A complete input call is answered like a complete call, for the word around the caret of the input. Its list is not the document's latest list, but a
/// describe call finds the items of the latest one of both kinds.
///
/// After [`FakeLanguageService::hold_answers`], [`FakeLanguageService::hold_completions`],
/// [`FakeLanguageService::hold_descriptions`] or [`FakeLanguageService::hold_commits`], a call of that kind waits
/// until the test answers it, with the matching `answer_` method, or forever. The chosen words should not overlap one
/// another in the texts a test uses.
#[derive(Debug, Default)]
pub struct FakeLanguageService {
    /// What the documents answer with and what they were given, shared with each of them.
    shared: Arc<Mutex<FakeLanguageServiceShared>>,
}

impl FakeLanguageService {
    /// Makes the answers, from the next one on, give every occurrence of `word` the classification `classification`.
    pub fn classify_word(&self, word: &str, classification: Classification) {
        self.shared.lock().words.push((word.to_owned(), classification));
    }

    /// Makes the service one that was started anew, which the documents report with [`LanguageDocument::service_run`](crate::LanguageDocument::service_run).
    /// It tells nobody, and keeps what the test chose.
    pub fn restart(&self) {
        let mut shared = self.shared.lock();
        shared.run = shared.run.saturating_add(1);
    }

    /// Makes every later classify call wait until the test answers it.
    pub fn hold_answers(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::Classify);
    }

    /// Makes every later count call, answered at once or by [`FakeLanguageService::answer_count`], answer `count` for a name that is `name`. Names without a
    /// chosen count get none.
    pub fn count_name(&self, name: &str, count: ReferenceCount) {
        self.shared.lock().counts.push((name.to_owned(), count));
    }

    /// Makes every later highlight call, answered at once or by [`FakeLanguageService::answer_highlights`], find `name` wherever the text has it as a whole
    /// word, the first time as the definition. Other names are no symbols.
    pub fn highlight_name(&self, name: &str) {
        self.shared.lock().symbols.push(name.to_owned());
    }

    /// Makes every later describe symbol call, answered at once or by [`FakeLanguageService::answer_information`], give `information` for the places in its
    /// range and directly behind it. The one told first wins; other places have nothing to describe.
    pub fn describe_symbol(&self, information: SymbolInformation) {
        self.shared.lock().information.push(information);
    }

    /// Makes every later call that finds diagnostics answer `found` at once, as far as its places are in the text. None are found until then.
    pub fn report_diagnostics(&self, found: DocumentDiagnostics) {
        self.shared.lock().diagnostics = found;
    }

    /// Gives the language a formatter, which formats by itself after `triggers`. Every later format call, answered at once or by
    /// [`FakeLanguageService::answer_format`], gives the edits that [`FakeLanguageService::replace_when_formatting`] tells about.
    pub fn format_after(&self, triggers: Vec<FormattingTrigger>) {
        self.shared.lock().triggers = Some(triggers);
    }

    /// Makes every later format answer replace `old` by `new` wherever the text has it, whatever the scope is. The texts told about must not overlap in a text.
    pub fn replace_when_formatting(&self, old: &str, new: &str) {
        self.shared.lock().formatting.push((old.to_owned(), new.to_owned()));
    }

    /// Makes every later format call wait until the test answers it.
    pub fn hold_formatting(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::Format);
    }

    /// Returns every format call, oldest first, as the text it was made for, its scope and its style.
    pub fn format_calls(&self) -> Vec<(TextSnapshot, FormattingScope, FormattingStyle)> {
        self.shared.lock().format_calls.iter().map(|call| (call.request.snapshot.clone(), call.request.scope.clone(), call.request.style)).collect()
    }

    /// Returns whether the future of the format call numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_format_cancelled(&self, call: usize) -> bool {
        self.shared.lock().format_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the format call numbered `call` as an unheld call is answered.
    pub fn answer_format(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.format_calls.get(call) else { return };
            shared.formatted(&found.request.snapshot)
        };
        self.answer_format_with(call, Ok(answer));
    }

    /// Answers the format call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_format_with(&self, call: usize, answer: Result<FormattedCode, LanguageServiceError>) {
        let waker = self.shared.lock().format_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Gives the language quick actions: every later call for a list, answered at once or by [`FakeLanguageService::answer_quick_actions`], gives `actions`,
    /// wherever it is made. The number of the list is that of the call.
    pub fn offer_quick_actions(&self, actions: Vec<QuickAction>) {
        self.shared.lock().quick_actions = Some(actions);
    }

    /// Makes every later call for quick actions wait until the test answers it.
    pub fn hold_quick_actions(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::QuickActions);
    }

    /// Returns every call for quick actions, oldest first, as the text it was made for and its selection.
    pub fn quick_action_calls(&self) -> Vec<(TextSnapshot, Range<ByteOffset>)> {
        self.shared.lock().quick_action_calls.iter().map(|call| (call.request.snapshot.clone(), call.request.selection.clone())).collect()
    }

    /// Returns whether the future of the call for quick actions numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_quick_actions_cancelled(&self, call: usize) -> bool {
        self.shared.lock().quick_action_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the call for quick actions numbered `call` as an unheld call is answered.
    pub fn answer_quick_actions(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.quick_action_calls.get(call) else { return };
            shared.quick_action_list(&found.request.snapshot, call)
        };
        self.answer_quick_actions_with(call, Ok(answer));
    }

    /// Answers the call for quick actions numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_quick_actions_with(&self, call: usize, answer: Result<QuickActionList, LanguageServiceError>) {
        let waker = self.shared.lock().quick_action_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Returns every call for the changes of a quick action, oldest first, as the text it was made for, the list and the action. Each waits until
    /// [`FakeLanguageService::answer_quick_action_changes_with`] answers it.
    pub fn quick_action_changes_calls(&self) -> Vec<(TextSnapshot, QuickActionListId, QuickActionId)> {
        self.shared.lock().quick_action_changes_calls.iter().map(|call| (call.request.snapshot.clone(), call.request.list, call.request.action)).collect()
    }

    /// Returns whether the future of the call for changes numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_quick_action_changes_cancelled(&self, call: usize) -> bool {
        self.shared.lock().quick_action_changes_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the call for the changes of a quick action numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_quick_action_changes_with(&self, call: usize, answer: Result<QuickActionChanges, LanguageServiceError>) {
        let waker = self.shared.lock().quick_action_changes_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Lets the language remove and sort imports.
    pub fn offer_organizing_imports(&self) {
        self.shared.lock().organizes_imports = true;
    }

    /// Returns every call to organize imports, oldest first, as the text it was made for and its action. Each waits until
    /// [`FakeLanguageService::answer_organize_with`] answers it.
    pub fn organize_calls(&self) -> Vec<(TextSnapshot, ImportsAction)> {
        self.shared.lock().organize_calls.iter().map(|call| (call.request.snapshot.clone(), call.request.action)).collect()
    }

    /// Returns whether the future of the call to organize imports numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_organize_cancelled(&self, call: usize) -> bool {
        self.shared.lock().organize_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the call to organize imports numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_organize_with(&self, call: usize, answer: Result<OrganizedImports, LanguageServiceError>) {
        let waker = self.shared.lock().organize_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Lets the language rename symbols.
    pub fn offer_rename(&self) {
        self.shared.lock().can_rename = true;
    }

    /// Returns every call for the places of a rename, oldest first, as the text it was made for and its target. Each waits until
    /// [`FakeLanguageService::answer_rename_places_with`] answers it.
    pub fn rename_places_calls(&self) -> Vec<(TextSnapshot, RenameTarget)> {
        self.shared.lock().rename_places_calls.iter().map(|call| (call.request.snapshot.clone(), call.request.target)).collect()
    }

    /// Returns whether the future of the call for places numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_rename_places_cancelled(&self, call: usize) -> bool {
        self.shared.lock().rename_places_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the call for the places of a rename numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_rename_places_with(&self, call: usize, answer: Result<RenamePlaces, LanguageServiceError>) {
        let waker = self.shared.lock().rename_places_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Returns every call for the edits of a rename, oldest first, as the text it was made for, its target and the new name. Each waits until
    /// [`FakeLanguageService::answer_rename_with`] answers it.
    pub fn rename_calls(&self) -> Vec<(TextSnapshot, RenameTarget, String)> {
        self.shared.lock().rename_calls.iter().map(|call| (call.request.snapshot.clone(), call.request.target, call.request.new_name.clone())).collect()
    }

    /// Returns whether the future of the call for edits numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_rename_cancelled(&self, call: usize) -> bool {
        self.shared.lock().rename_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the call for the edits of a rename numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_rename_with(&self, call: usize, answer: Result<RenameChanges, LanguageServiceError>) {
        let waker = self.shared.lock().rename_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Makes every later describe symbol call wait until the test answers it.
    pub fn hold_information(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::DescribeSymbol);
    }

    /// Returns every describe symbol call, oldest first, as the number of the document it was made on, the text and the position.
    pub fn information_calls(&self) -> Vec<(usize, TextSnapshot, ByteOffset)> {
        let shared = self.shared.lock();
        shared.information_calls.iter().map(|call| (call.document, call.request.snapshot.clone(), call.request.position)).collect()
    }

    /// Returns whether the future of the describe symbol call numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_information_cancelled(&self, call: usize) -> bool {
        self.shared.lock().information_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the describe symbol call numbered `call` as an unheld call is answered.
    pub fn answer_information(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.information_calls.get(call) else { return };
            shared.information_at(found.request.position)
        };
        self.answer_information_with(call, Ok(answer));
    }

    /// Answers the describe symbol call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_information_with(&self, call: usize, answer: Result<Option<SymbolInformation>, LanguageServiceError>) {
        let waker = self.shared.lock().information_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Makes every later describe call answer `call` for a caret between the bracket that it opens with in the text asked about and the `closing` that ends it.
    /// The one told last wins, so that inner calls are told after outer ones.
    pub fn describe_call(&self, call: CallInformation, closing: char) {
        self.shared.lock().calls.push((call, closing));
    }

    /// Makes every later describe call wait until the test answers it.
    pub fn hold_calls(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::DescribeCall);
    }

    /// Returns every describe call, oldest first, as the number of the document it was made on, the text, the caret and the typed character.
    pub fn call_requests(&self) -> Vec<(usize, TextSnapshot, ByteOffset, Option<char>)> {
        let shared = self.shared.lock();
        shared.call_calls.iter().map(|call| (call.document, call.request.snapshot.clone(), call.request.caret, call.request.typed)).collect()
    }

    /// Returns whether the future of the describe call numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_call_cancelled(&self, call: usize) -> bool {
        self.shared.lock().call_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the describe call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_call_with(&self, call: usize, answer: Result<Option<CallInformation>, LanguageServiceError>) {
        let waker = self.shared.lock().call_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Makes every later inheritance margin call answer `items` that begin inside the range asked for, leaving out
    /// global imports when the call asks for none.
    pub fn inherit(&self, items: Vec<InheritanceMarginItem>) {
        self.shared.lock().inheritance_items = items;
    }

    /// Makes every later inheritance margin call wait until the test answers it.
    pub fn hold_inheritance(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::InheritanceMargin);
    }

    /// Returns every inheritance margin call, oldest first, as the document number, the text, the range and what it
    /// asked about global imports.
    pub fn inheritance_calls(&self) -> Vec<(usize, TextSnapshot, Range<ByteOffset>, GlobalImports)> {
        let shared = self.shared.lock();
        shared
            .inheritance_calls
            .iter()
            .map(|call| (call.document, call.request.snapshot.clone(), call.request.range.clone(), call.request.global_imports))
            .collect()
    }

    /// Returns whether the future of the inheritance margin call numbered `call` was dropped before it gave its
    /// answer, which cancels the call.
    pub fn is_inheritance_cancelled(&self, call: usize) -> bool {
        self.shared.lock().inheritance_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the inheritance margin call numbered `call` as an unheld call is answered.
    pub fn answer_inheritance(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.inheritance_calls.get(call) else { return };
            shared.inheritance_of(&found.request.snapshot, found.request.range.clone(), found.request.global_imports)
        };
        self.answer_inheritance_with(call, Ok(answer));
    }

    /// Answers the inheritance margin call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_inheritance_with(&self, call: usize, answer: Result<Vec<InheritanceMarginItem>, LanguageServiceError>) {
        let waker = self.shared.lock().inheritance_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Makes every later symbol location call for `relation` answer `locations`.
    pub fn set_symbol_locations(&self, relation: SymbolRelation, locations: Vec<SymbolLocation>) {
        self.shared.lock().symbol_locations.push((relation, locations));
    }

    /// Makes every later symbol location answer name `name` as the symbol at the position.
    pub fn set_symbol_name(&self, name: impl Into<String>) {
        self.shared.lock().symbol_name = name.into();
    }

    /// Makes every later symbol location call wait until the test answers it.
    pub fn hold_symbol_locations(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::SymbolLocations);
    }

    /// Returns every symbol location call, oldest first, as the number of the document it was made on, the text, the position and the relation.
    pub fn symbol_location_calls(&self) -> Vec<(usize, TextSnapshot, ByteOffset, SymbolRelation)> {
        let shared = self.shared.lock();
        shared.symbol_location_calls.iter().map(|call| (call.document, call.request.snapshot.clone(), call.request.position, call.request.relation)).collect()
    }

    /// Returns how many symbol location calls are still waiting for their answer, with their future kept.
    pub fn pending_symbol_location_count(&self) -> usize {
        self.shared.lock().symbol_location_calls.iter().filter(|call| call.is_pending()).count()
    }

    /// Returns whether the future of the symbol location call numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_symbol_locations_cancelled(&self, call: usize) -> bool {
        self.shared.lock().symbol_location_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the symbol location call numbered `call` as an unheld call is answered.
    pub fn answer_symbol_locations(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.symbol_location_calls.get(call) else { return };
            shared.symbol_locations_for(found.request.relation)
        };
        self.answer_symbol_locations_with(call, Ok(answer));
    }

    /// Answers the symbol location call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_symbol_locations_with(&self, call: usize, answer: Result<SymbolLocations, LanguageServiceError>) {
        let waker = self.shared.lock().symbol_location_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Makes every later search for references tell `steps`, one after the other, and then wait for what the test tells with
    /// [`FakeLanguageService::tell_references`]. Without this a search is over at once without a symbol.
    pub fn find_references_in(&self, steps: Vec<Result<ReferenceSearchStep, LanguageServiceError>>) {
        self.shared.lock().reference_steps = Some(steps);
    }

    /// Makes the search for references numbered `call` tell `step` behind what it has to tell already.
    pub fn tell_references(&self, call: usize, step: Result<ReferenceSearchStep, LanguageServiceError>) {
        let waker = self.shared.lock().reference_searches.get_mut(call).and_then(|found| {
            found.steps.push_back(step);
            found.waker.take()
        });
        wake(waker);
    }

    /// Returns every search for references, oldest first, as the number of the document it was made on, the text and the position.
    pub fn reference_searches(&self) -> Vec<(usize, TextSnapshot, ByteOffset)> {
        self.shared.lock().reference_searches.iter().map(|call| (call.document, call.snapshot.clone(), call.position)).collect()
    }

    /// Returns how many steps of the search for references numbered `call` were asked for.
    pub fn asked_reference_steps(&self, call: usize) -> usize {
        self.shared.lock().reference_searches.get(call).map_or(0, |found| found.asked_count)
    }

    /// Returns whether the search for references numbered `call` was dropped before it was over, which cancels it.
    pub fn is_reference_search_cancelled(&self, call: usize) -> bool {
        self.shared.lock().reference_searches.get(call).is_some_and(|found| found.is_cancelled)
    }

    /// Makes every later highlight call wait until the test answers it.
    pub fn hold_highlights(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::Highlight);
    }

    /// Returns every highlight call, oldest first, as the number of the document it was made on, the text and the position.
    pub fn highlight_calls(&self) -> Vec<(usize, TextSnapshot, ByteOffset)> {
        let shared = self.shared.lock();
        shared.highlight_calls.iter().map(|call| (call.document, call.request.snapshot.clone(), call.request.position)).collect()
    }

    /// Returns whether the future of the highlight call numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_highlight_cancelled(&self, call: usize) -> bool {
        self.shared.lock().highlight_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the highlight call numbered `call` as an unheld call is answered.
    pub fn answer_highlights(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.highlight_calls.get(call) else { return };
            shared.highlights_of(&found.request.snapshot, found.request.position)
        };
        self.answer_highlights_with(call, Ok(answer));
    }

    /// Answers the highlight call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_highlights_with(&self, call: usize, answer: Result<Vec<SymbolHighlight>, LanguageServiceError>) {
        let waker = self.shared.lock().highlight_calls.get_mut(call).and_then(|found| found.give(answer));
        if let Some(waiting) = waker {
            waiting.wake();
        }
    }

    /// Makes every later count call wait until the test answers it.
    pub fn hold_counts(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::Count);
    }

    /// Returns every count call, oldest first, as the number of the document it was made on, the name it asked about and the limit it gave.
    pub fn count_calls(&self) -> Vec<(usize, String, u32)> {
        let shared = self.shared.lock();
        shared.count_calls.iter().map(|call| (call.document, name_at(&call.request.snapshot, call.request.name), call.request.limit)).collect()
    }

    /// Returns how many count calls are still waiting for their answer, with their future kept.
    pub fn waiting_count_calls(&self) -> usize {
        self.shared.lock().count_calls.iter().filter(|call| call.is_pending()).count()
    }

    /// Returns whether the future of the count call numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_count_cancelled(&self, call: usize) -> bool {
        self.shared.lock().count_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the count call numbered `call` as an unheld call is answered.
    pub fn answer_count(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.count_calls.get(call) else { return };
            shared.count_of(&found.request.snapshot, found.request.name)
        };
        self.answer_count_with(call, Ok(answer));
    }

    /// Answers the count call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_count_with(&self, call: usize, answer: Result<Option<ReferenceCount>, LanguageServiceError>) {
        let waker = self.shared.lock().count_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Makes every later search for callers answer `callers` for a name that is `name`. Names without chosen callers have none.
    pub fn call_name(&self, name: &str, callers: Vec<CallingMethod>) {
        self.shared.lock().callers.push((name.to_owned(), callers));
    }

    /// Makes every later search for callers wait until the test answers it.
    pub fn hold_callers(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::Callers);
    }

    /// Returns every search for callers, oldest first, as the name it asked about and the projects it named.
    pub fn caller_calls(&self) -> Vec<(String, Vec<PathBuf>)> {
        let shared = self.shared.lock();
        shared.caller_calls.iter().map(|call| (name_at(&call.request.snapshot, call.request.name), call.request.projects.clone())).collect()
    }

    /// Returns whether the future of the search for callers numbered `call` was dropped before it gave its answer, which cancels the search.
    pub fn is_caller_search_cancelled(&self, call: usize) -> bool {
        self.shared.lock().caller_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the search for callers numbered `call` with `answer`. One whose future was dropped never gives it.
    pub fn answer_callers_with(&self, call: usize, answer: Result<Vec<CallingMethod>, LanguageServiceError>) {
        let waker = self.shared.lock().caller_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Returns the path and the text of every document opened, oldest first.
    pub fn opened_documents(&self) -> Vec<(PathBuf, TextSnapshot)> {
        self.shared.lock().documents.iter().map(|document| (document.path.clone(), document.opened.clone())).collect()
    }

    /// Returns every text the document numbered `document` was given after it was opened, with the changes each came
    /// with, oldest first; none for a document that was not opened.
    pub fn updates(&self, document: usize) -> Vec<(TextSnapshot, Option<ChangedPlaces>)> {
        self.shared.lock().documents.get(document).map_or_else(Vec::new, |found| found.updates.clone())
    }

    /// Returns whether the document numbered `document` was dropped, which closes it.
    pub fn is_closed(&self, document: usize) -> bool {
        self.shared.lock().documents.get(document).is_some_and(|found| found.is_closed)
    }

    /// Returns every classify call, oldest first, as the number of the document it was made on, the text it was made
    /// for and the range it asked for.
    pub fn classify_calls(&self) -> Vec<(usize, TextSnapshot, Range<ByteOffset>)> {
        self.shared.lock().classify_calls.iter().map(|call| (call.document, call.request.snapshot.clone(), call.request.range.clone())).collect()
    }

    /// Returns how many classify calls are still waiting for their answer, with their future kept.
    pub fn pending_call_count(&self) -> usize {
        self.shared.lock().classify_calls.iter().filter(|call| call.is_pending()).count()
    }

    /// Returns whether the future of the classify call numbered `call` was dropped before it gave its answer, which
    /// cancels the call.
    pub fn is_cancelled(&self, call: usize) -> bool {
        self.shared.lock().classify_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the classify call numbered `call` with the chosen words inside its range, as an unheld call is answered.
    pub fn answer(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.classify_calls.get(call) else { return };
            shared.words_in(&found.request.snapshot, found.request.range.clone())
        };
        self.answer_with(call, Ok(answer));
    }

    /// Answers the classify call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_with(&self, call: usize, answer: Result<ClassificationUpdate, LanguageServiceError>) {
        let waker = self.shared.lock().classify_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Makes every later complete call, answered at once or by [`FakeLanguageService::answer_completion`], answer a
    /// list of `items` for the word around its caret.
    pub fn offer_completions(&self, items: Vec<CompletionItem>) {
        self.shared.lock().offered_items = Some(items);
    }

    /// Makes every later complete call, answered at once or by [`FakeLanguageService::answer_completion`], answer that
    /// nothing is offered, so no list opens. This is the default.
    pub fn offer_no_completions(&self) {
        self.shared.lock().offered_items = None;
    }

    /// Makes every later complete call wait until the test answers it.
    pub fn hold_completions(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::Complete);
    }

    /// Returns every complete call, oldest first, as the number of the document it was made on, the text it was made
    /// for, the caret and the trigger it gave.
    pub fn complete_calls(&self) -> Vec<(usize, TextSnapshot, ByteOffset, CompletionTrigger)> {
        self.shared
            .lock()
            .completion_calls
            .iter()
            .map(|call| (call.document, call.request.snapshot.clone(), call.request.caret, call.request.trigger))
            .collect()
    }

    /// Returns how many complete calls are still waiting for their answer, with their future kept.
    pub fn pending_completion_count(&self) -> usize {
        self.shared.lock().completion_calls.iter().filter(|call| call.is_pending()).count()
    }

    /// Returns whether the future of the complete call numbered `call` was dropped before it gave its answer, which
    /// cancels the call.
    pub fn is_completion_cancelled(&self, call: usize) -> bool {
        self.shared.lock().completion_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the complete call numbered `call` with the items offered now, as an unheld call is answered.
    pub fn answer_completion(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.completion_calls.get(call) else { return };
            shared.offered_list(&found.request.snapshot, found.request.caret)
        };
        self.answer_completion_with(call, Ok(answer));
    }

    /// Answers the complete call numbered `call` with `answer`, which becomes its document's latest list when it is
    /// one. A call whose future was dropped never gives it.
    pub fn answer_completion_with(&self, call: usize, answer: Result<Option<CompletionList>, LanguageServiceError>) {
        let waker = {
            let mut shared = self.shared.lock();
            let Some(found) = shared.completion_calls.get_mut(call) else { return };
            let document = found.document;
            let is_pending = found.is_pending();
            if is_pending && let Ok(Some(list)) = &answer {
                shared.remember_list(document, list);
            }
            shared.completion_calls.get_mut(call).and_then(|answered| answered.give(answer))
        };
        wake(waker);
    }

    /// Makes every later complete input call wait until the test answers it.
    pub fn hold_input_completions(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::CompleteInput);
    }

    /// Returns every complete input call, oldest first.
    pub fn input_completions(&self) -> Vec<FakeInputCompletion> {
        self.shared.lock().input_completion_calls.iter().map(|call| call.request.clone()).collect()
    }

    /// Returns whether the future of the complete input call numbered `call` was dropped before it gave its answer, which cancels the call.
    pub fn is_input_completion_cancelled(&self, call: usize) -> bool {
        self.shared.lock().input_completion_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the complete input call numbered `call` with the items offered now, as an unheld call is answered.
    pub fn answer_input_completion(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.input_completion_calls.get(call) else { return };
            shared.offered_list(&found.request.input, found.request.caret)
        };
        self.answer_input_completion_with(call, Ok(answer));
    }

    /// Answers the complete input call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_input_completion_with(&self, call: usize, answer: Result<Option<CompletionList>, LanguageServiceError>) {
        let waker = {
            let mut shared = self.shared.lock();
            let Some(document) = shared.input_completion_calls.get(call).filter(|found| found.is_pending()).map(|found| found.document) else { return };
            if let Ok(Some(list)) = &answer {
                shared.remember_input_list(document, list);
            }
            shared.input_completion_calls.get_mut(call).and_then(|answered| answered.give(answer))
        };
        wake(waker);
    }

    /// Makes every later describe call for the item `item` answer `description`.
    pub fn describe_item(&self, item: CompletionItemId, description: CompletionDescription) {
        self.shared.lock().descriptions.push((item, description));
    }

    /// Makes every later describe call wait until the test answers it.
    pub fn hold_descriptions(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::Describe);
    }

    /// Returns every describe call, oldest first, as the number of the document it was made on and the item it asked
    /// about.
    pub fn describe_calls(&self) -> Vec<(usize, CompletionItemId)> {
        self.shared.lock().description_calls.iter().map(|call| (call.document, call.request)).collect()
    }

    /// Returns whether the future of the describe call numbered `call` was dropped before it gave its answer, which
    /// cancels the call.
    pub fn is_description_cancelled(&self, call: usize) -> bool {
        self.shared.lock().description_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the describe call numbered `call` as an unheld call is answered.
    pub fn answer_description(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.description_calls.get(call) else { return };
            shared.description_of(found.document, found.request)
        };
        self.answer_description_with(call, answer);
    }

    /// Answers the describe call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_description_with(&self, call: usize, answer: Result<CompletionDescription, LanguageServiceError>) {
        let waker = self.shared.lock().description_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }

    /// Makes every later commit call for the item `item` answer `edits`, in the offsets of the version it was asked
    /// for, which is that of the item's list, and put the caret at `caret` (`None` puts it after the last edit's text).
    pub fn commit_item(&self, item: CompletionItemId, edits: Vec<TextEdit>, caret: Option<ByteOffset>) {
        self.shared.lock().commits.push((item, edits, caret));
    }

    /// Makes every later commit call wait until the test answers it.
    pub fn hold_commits(&self) {
        self.shared.lock().held_kinds.push(FakeCallKind::Commit);
    }

    /// Returns every commit call, oldest first, as the number of the document it was made on, the text it was made for,
    /// the item it commits and the character that committed it.
    pub fn commit_calls(&self) -> Vec<(usize, TextSnapshot, CompletionItemId, Option<char>)> {
        self.shared
            .lock()
            .commit_calls
            .iter()
            .map(|call| (call.document, call.request.snapshot.clone(), call.request.item, call.request.commit_character))
            .collect()
    }

    /// Returns whether the future of the commit call numbered `call` was dropped before it gave its answer, which
    /// cancels the call.
    pub fn is_commit_cancelled(&self, call: usize) -> bool {
        self.shared.lock().commit_calls.get(call).is_some_and(FakeCall::is_cancelled)
    }

    /// Answers the commit call numbered `call` as an unheld call is answered.
    pub fn answer_commit(&self, call: usize) {
        let answer = {
            let shared = self.shared.lock();
            let Some(found) = shared.commit_calls.get(call) else { return };
            shared.commit_of(&found.request)
        };
        self.answer_commit_with(call, answer);
    }

    /// Answers the commit call numbered `call` with `answer`. A call whose future was dropped never gives it.
    pub fn answer_commit_with(&self, call: usize, answer: Result<CompletionCommit, LanguageServiceError>) {
        let waker = self.shared.lock().commit_calls.get_mut(call).and_then(|found| found.give(answer));
        wake(waker);
    }
}

impl LanguageService for FakeLanguageService {
    fn open_document(&self, path: &Path, snapshot: &TextSnapshot) -> Box<dyn LanguageDocument> {
        let mut shared = self.shared.lock();
        let document = shared.documents.len();
        shared.documents.push(FakeOpenedDocument {
            path: path.to_path_buf(),
            opened: snapshot.clone(),
            updates: Vec::new(),
            latest_list: None,
            latest_input_list: None,
            is_closed: false,
        });
        Box::new(FakeLanguageDocument::new(Arc::clone(&self.shared), document))
    }
}

/// What a [`FakeLanguageService`] shares with its documents.
#[derive(Debug, Default)]
pub(crate) struct FakeLanguageServiceShared {
    /// How often the service was started anew.
    pub(crate) run: u64,
    /// The words to classify, with the classification of each.
    pub(crate) words: Vec<(String, Classification)>,
    /// The kinds of call that wait for the test to answer them.
    pub(crate) held_kinds: Vec<FakeCallKind>,
    /// Every document opened, oldest first.
    pub(crate) documents: Vec<FakeOpenedDocument>,
    /// Every classify call, oldest first.
    pub(crate) classify_calls: Vec<FakeCall<FakeClassifyRequest, ClassificationUpdate>>,
    /// The counts chosen for names, oldest first; the last one chosen for a name wins.
    pub(crate) counts: Vec<(String, ReferenceCount)>,
    /// Every count call, oldest first.
    pub(crate) count_calls: Vec<FakeCall<FakeCountRequest, Option<ReferenceCount>>>,
    /// The callers chosen for names, oldest first; the last ones chosen for a name win.
    pub(crate) callers: Vec<(String, Vec<CallingMethod>)>,
    /// Every search for callers, oldest first.
    pub(crate) caller_calls: Vec<FakeCall<FakeCallersRequest, Vec<CallingMethod>>>,
    /// The items inheritance margin calls answer with.
    pub(crate) inheritance_items: Vec<InheritanceMarginItem>,
    /// Every inheritance margin call, oldest first.
    pub(crate) inheritance_calls: Vec<FakeCall<FakeInheritanceRequest, Vec<InheritanceMarginItem>>>,
    /// The names that are symbols.
    pub(crate) symbols: Vec<String>,
    /// Every highlight call, oldest first.
    pub(crate) highlight_calls: Vec<FakeCall<FakeHighlightRequest, Vec<SymbolHighlight>>>,
    /// What there is to tell about places.
    pub(crate) information: Vec<SymbolInformation>,
    /// What is wrong in every text.
    pub(crate) diagnostics: DocumentDiagnostics,
    /// What formats code without being asked, once the language has a formatter.
    pub(crate) triggers: Option<Vec<FormattingTrigger>>,
    /// The texts that formatting replaces, each with its new text.
    pub(crate) formatting: Vec<(String, String)>,
    /// Every format call, oldest first.
    pub(crate) format_calls: Vec<FakeCall<FakeFormatRequest, FormattedCode>>,
    /// The actions that the language offers everywhere, once it has quick actions.
    pub(crate) quick_actions: Option<Vec<QuickAction>>,
    /// Every call for quick actions, oldest first.
    pub(crate) quick_action_calls: Vec<FakeCall<FakeQuickActionsRequest, QuickActionList>>,
    /// Every call for the changes of a quick action, oldest first.
    pub(crate) quick_action_changes_calls: Vec<FakeCall<FakeQuickActionChangesRequest, QuickActionChanges>>,
    /// Whether the language can remove and sort imports.
    pub(crate) organizes_imports: bool,
    /// Every call to organize imports, oldest first.
    pub(crate) organize_calls: Vec<FakeCall<FakeOrganizeRequest, OrganizedImports>>,
    /// Whether the language can rename symbols.
    pub(crate) can_rename: bool,
    /// Every call for the places of a rename, oldest first.
    pub(crate) rename_places_calls: Vec<FakeCall<FakeRenamePlacesRequest, RenamePlaces>>,
    /// Every call for the edits of a rename, oldest first.
    pub(crate) rename_calls: Vec<FakeCall<FakeRenameRequest, RenameChanges>>,
    /// Every describe symbol call, oldest first.
    pub(crate) information_calls: Vec<FakeCall<FakeInformationRequest, Option<SymbolInformation>>>,
    /// The calls that there are to tell about, each with the bracket that closes it.
    pub(crate) calls: Vec<(CallInformation, char)>,
    /// Every describe call, oldest first.
    pub(crate) call_calls: Vec<FakeCall<FakeCallRequest, Option<CallInformation>>>,
    /// The short name of the symbol that symbol location calls answer with.
    pub(crate) symbol_name: String,
    /// The places chosen for each relation, oldest first; the last one chosen for a relation wins.
    pub(crate) symbol_locations: Vec<(SymbolRelation, Vec<SymbolLocation>)>,
    /// Every symbol location call, oldest first.
    pub(crate) symbol_location_calls: Vec<FakeCall<FakeSymbolLocationRequest, SymbolLocations>>,
    /// The steps that searches for references tell; `None` ends them at once without a symbol.
    pub(crate) reference_steps: Option<Vec<Result<ReferenceSearchStep, LanguageServiceError>>>,
    /// Every search for references, oldest first.
    pub(crate) reference_searches: Vec<FakeReferenceSearchCall>,
    /// The items complete calls offer; `None` offers no list.
    pub(crate) offered_items: Option<Vec<CompletionItem>>,
    /// Every complete call, oldest first.
    pub(crate) completion_calls: Vec<FakeCall<FakeCompleteRequest, Option<CompletionList>>>,
    /// Every complete input call, oldest first.
    pub(crate) input_completion_calls: Vec<FakeCall<FakeInputCompletion, Option<CompletionList>>>,
    /// The descriptions chosen for items, oldest first; the last one chosen for an item wins.
    pub(crate) descriptions: Vec<(CompletionItemId, CompletionDescription)>,
    /// Every describe call, oldest first, with the item it asked about.
    pub(crate) description_calls: Vec<FakeCall<CompletionItemId, CompletionDescription>>,
    /// The edits and caret chosen for committing items, oldest first; the last ones chosen for an item win.
    pub(crate) commits: Vec<(CompletionItemId, Vec<TextEdit>, Option<ByteOffset>)>,
    /// Every commit call, oldest first.
    pub(crate) commit_calls: Vec<FakeCall<FakeCommitRequest, CompletionCommit>>,
}

impl FakeLanguageServiceShared {
    /// Returns whether calls of the kind `kind` wait for the test to answer them.
    pub(crate) fn is_held(&self, kind: FakeCallKind) -> bool {
        self.held_kinds.contains(&kind)
    }

    /// Returns the classify calls, for the future of one of them.
    pub(crate) const fn classify_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeClassifyRequest, ClassificationUpdate>> {
        &mut self.classify_calls
    }

    /// Returns the searches for callers, for the future of one of them.
    pub(crate) const fn caller_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeCallersRequest, Vec<CallingMethod>>> {
        &mut self.caller_calls
    }

    /// Returns the count calls, for the future of one of them.
    pub(crate) const fn count_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeCountRequest, Option<ReferenceCount>>> {
        &mut self.count_calls
    }

    /// Returns the inheritance margin calls, for the future of one of them.
    pub(crate) const fn inheritance_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeInheritanceRequest, Vec<InheritanceMarginItem>>> {
        &mut self.inheritance_calls
    }

    /// Returns the configured inheritance margin items that begin inside `range`, leaving out global imports when
    /// `global_imports` is [`GlobalImports::LeftOut`].
    pub(crate) fn inheritance_of(&self, snapshot: &TextSnapshot, range: Range<ByteOffset>, global_imports: GlobalImports) -> Vec<InheritanceMarginItem> {
        self.inheritance_items
            .iter()
            .filter(|item| snapshot.line_start(item.line).is_some_and(|start| start >= range.start && start < range.end))
            .filter(|item| {
                global_imports == GlobalImports::Included || !item.targets.iter().all(|target| target.relationship == InheritanceRelationship::InheritedImport)
            })
            .cloned()
            .collect()
    }

    /// Returns the highlight calls, for the future of one of them.
    pub(crate) const fn highlight_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeHighlightRequest, Vec<SymbolHighlight>>> {
        &mut self.highlight_calls
    }

    /// Returns the format calls, for the future of one of them.
    pub(crate) const fn format_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeFormatRequest, FormattedCode>> {
        &mut self.format_calls
    }

    /// Returns the edits that replace the texts told about in `snapshot`.
    pub(crate) fn formatted(&self, snapshot: &TextSnapshot) -> FormattedCode {
        let text = snapshot.to_text();
        let edits_of = |(old, new): &(String, String)| -> Vec<TextEdit> {
            let edit = |(start, found): (usize, &str)| TextEdit::new(ByteOffset::new(start)..ByteOffset::new(start + found.len()), new.clone());
            text.match_indices(old.as_str()).map(edit).collect()
        };
        let mut edits: Vec<TextEdit> = self.formatting.iter().flat_map(edits_of).collect();
        edits.sort_by_key(|edit| edit.range.start);
        FormattedCode { version: snapshot.version(), edits }
    }

    /// Returns the calls for quick actions, for the future of one of them.
    pub(crate) const fn quick_action_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeQuickActionsRequest, QuickActionList>> {
        &mut self.quick_action_calls
    }

    /// Returns the calls for the changes of a quick action, for the future of one of them.
    pub(crate) const fn quick_action_changes_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeQuickActionChangesRequest, QuickActionChanges>> {
        &mut self.quick_action_changes_calls
    }

    /// Returns the calls to organize imports, for the future of one of them.
    pub(crate) const fn organize_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeOrganizeRequest, OrganizedImports>> {
        &mut self.organize_calls
    }

    /// Returns the calls for the places of a rename, for the future of one of them.
    pub(crate) const fn rename_places_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeRenamePlacesRequest, RenamePlaces>> {
        &mut self.rename_places_calls
    }

    /// Returns the calls for the edits of a rename, for the future of one of them.
    pub(crate) const fn rename_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeRenameRequest, RenameChanges>> {
        &mut self.rename_calls
    }

    /// Returns the list of the actions told about for `snapshot`, with the number of the call `call`.
    pub(crate) fn quick_action_list(&self, snapshot: &TextSnapshot, call: usize) -> QuickActionList {
        let id = QuickActionListId::new(u64::try_from(call).unwrap_or(u64::MAX));
        QuickActionList { id, version: snapshot.version(), actions: self.quick_actions.clone().unwrap_or_default() }
    }

    /// Returns the describe symbol calls, for the future of one of them.
    pub(crate) const fn information_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeInformationRequest, Option<SymbolInformation>>> {
        &mut self.information_calls
    }

    /// Returns what there is to tell about `position`.
    pub(crate) fn information_at(&self, position: ByteOffset) -> Option<SymbolInformation> {
        self.information.iter().find(|known| known.range.start <= position && position <= known.range.end).cloned()
    }

    /// Returns the describe calls, for the future of one of them.
    pub(crate) const fn call_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeCallRequest, Option<CallInformation>>> {
        &mut self.call_calls
    }

    /// Returns the call told last whose brackets in `snapshot` hold `caret`.
    pub(crate) fn call_at(&self, snapshot: &TextSnapshot, caret: ByteOffset) -> Option<CallInformation> {
        let holds = |(call, closing): &&(CallInformation, char)| {
            let inside = if call.open < caret { snapshot.text_in(call.open..caret).unwrap_or_default() } else { "".into() };
            let opening = inside.chars().next().filter(|first| matches!(first, '(' | '[' | '<'));
            opening.is_some_and(|opening| inside.matches(*closing).count() < inside.matches(opening).count())
        };
        self.calls.iter().rev().find(holds).map(|(call, _)| call.clone())
    }

    /// Returns the symbol location calls, for the future of one of them.
    pub(crate) const fn symbol_location_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeSymbolLocationRequest, SymbolLocations>> {
        &mut self.symbol_location_calls
    }

    /// Returns the symbol and the places chosen for `relation`, or none when none were chosen.
    pub(crate) fn symbol_locations_for(&self, relation: SymbolRelation) -> SymbolLocations {
        let locations = self.symbol_locations.iter().rev().find(|(chosen, _)| *chosen == relation).map_or_default(|(_, locations)| locations.clone());
        SymbolLocations { symbol: self.symbol_name.clone(), locations }
    }

    /// Records a search for references on the document numbered `document`, and returns its number.
    pub(crate) fn begin_reference_search(&mut self, document: usize, snapshot: &TextSnapshot, position: ByteOffset) -> usize {
        let without_symbol = || vec![Ok(ReferenceSearchStep::Finished { symbol: String::new(), has_more: false })];
        let steps = self.reference_steps.clone().unwrap_or_else(without_symbol).into();
        let call =
            FakeReferenceSearchCall { document, snapshot: snapshot.clone(), position, steps, asked_count: 0, waker: None, is_over: false, is_cancelled: false };
        self.reference_searches.push(call);
        self.reference_searches.len().saturating_sub(1)
    }

    /// Returns where `snapshot` has the name that `position` is in or directly behind, when it is a symbol.
    pub(crate) fn highlights_of(&self, snapshot: &TextSnapshot, position: ByteOffset) -> Vec<SymbolHighlight> {
        let before: usize = snapshot.chars_before(position).take_while(|character| is_name_character(*character)).map(char::len_utf8).sum();
        let name = name_at(snapshot, ByteOffset::new(position.get().saturating_sub(before)));
        if !self.symbols.contains(&name) {
            return Vec::new();
        }
        let text = snapshot.to_text();
        let is_whole = |start: &usize| {
            let follows_name = snapshot.character_before(ByteOffset::new(*start)).is_some_and(is_name_character);
            !follows_name && name_at(snapshot, ByteOffset::new(*start)) == name
        };
        let starts = text.match_indices(&name).map(|(start, _)| start).filter(is_whole);
        let kinds = once(SymbolHighlightKind::Definition).chain(repeat(SymbolHighlightKind::Reference));
        let range_at = |start: usize| ByteOffset::new(start)..ByteOffset::new(start.saturating_add(name.len()));
        starts.zip(kinds).map(|(start, kind)| SymbolHighlight { range: range_at(start), kind }).collect()
    }

    /// Returns the callers chosen for the name at `name` in `snapshot`.
    pub(crate) fn callers_of(&self, snapshot: &TextSnapshot, name: ByteOffset) -> Vec<CallingMethod> {
        let asked = name_at(snapshot, name);
        self.callers.iter().rev().find(|(called, _)| *called == asked).map(|(_, callers)| callers.clone()).unwrap_or_default()
    }

    /// Returns the count chosen for the name at `name` in `snapshot`, if there is one.
    pub(crate) fn count_of(&self, snapshot: &TextSnapshot, name: ByteOffset) -> Option<ReferenceCount> {
        let asked = name_at(snapshot, name);
        self.counts.iter().rev().find(|(counted, _)| *counted == asked).map(|(_, count)| *count)
    }

    /// Returns the complete calls, for the future of one of them.
    pub(crate) const fn completion_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeCompleteRequest, Option<CompletionList>>> {
        &mut self.completion_calls
    }

    /// Returns the complete input calls, for the future of one of them.
    pub(crate) const fn input_completion_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeInputCompletion, Option<CompletionList>>> {
        &mut self.input_completion_calls
    }

    /// Returns the describe calls, for the future of one of them.
    pub(crate) const fn description_calls_mut(&mut self) -> &mut Vec<FakeCall<CompletionItemId, CompletionDescription>> {
        &mut self.description_calls
    }

    /// Returns the commit calls, for the future of one of them.
    pub(crate) const fn commit_calls_mut(&mut self) -> &mut Vec<FakeCall<FakeCommitRequest, CompletionCommit>> {
        &mut self.commit_calls
    }

    /// Returns the update that gives every occurrence of the chosen words inside `range` of `snapshot` its
    /// classification.
    pub(crate) fn words_in(&self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> ClassificationUpdate {
        let text = snapshot.to_text();
        let mut spans: Vec<ClassifiedSpan> = self
            .words
            .iter()
            .filter(|(word, _)| !word.is_empty())
            .flat_map(|(word, classification)| {
                text.match_indices(word.as_str()).map(|(start, found)| ClassifiedSpan {
                    range: ByteOffset::new(start)..ByteOffset::new(start + found.len()),
                    classification: *classification,
                })
            })
            .filter(|span| span.range.start >= range.start && span.range.end <= range.end)
            .collect();
        spans.sort_by_key(|span| span.range.start);
        ClassificationUpdate { range, spans }
    }

    /// Returns the list of the offered items for the word around `caret` in `snapshot`, or `None` when no items are
    /// offered.
    pub(crate) fn offered_list(&self, snapshot: &TextSnapshot, caret: ByteOffset) -> Option<CompletionList> {
        self.offered_items.as_ref().map(|items| CompletionList {
            version: snapshot.version(),
            span: word_around(snapshot, caret),
            items: items.clone(),
            is_suggestion_mode_required: false,
        })
    }

    /// Makes `list` the latest list of the document numbered `document`.
    pub(crate) fn remember_list(&mut self, document: usize, list: &CompletionList) {
        if let Some(found) = self.documents.get_mut(document) {
            found.latest_list = Some(list.clone());
        }
    }

    /// Makes `list` the latest list for an input of the document numbered `document`.
    pub(crate) fn remember_input_list(&mut self, document: usize, list: &CompletionList) {
        if let Some(found) = self.documents.get_mut(document) {
            found.latest_input_list = Some(list.clone());
        }
    }

    /// Returns the description of the item `item` for the document numbered `document`: the one chosen for it, or its
    /// display text in the document's latest list, or a failure when that list has no such item.
    pub(crate) fn description_of(&self, document: usize, item: CompletionItemId) -> Result<CompletionDescription, LanguageServiceError> {
        if let Some((_, description)) = self.descriptions.iter().rev().find(|(described, _)| *described == item) {
            return Ok(description.clone());
        }
        self.latest_item(document, item)
            .map(|found| CompletionDescription { parts: vec![DescriptionPart { text: found.display_text.clone(), classification: None }] })
            .ok_or_else(|| no_such_item(item))
    }

    /// Returns the list answered last for the document numbered `document`, if there was one.
    pub(crate) fn latest_list(&self, document: usize) -> Option<CompletionList> {
        self.documents.get(document)?.latest_list.clone()
    }

    /// Returns the edits that `request` asks for: the ones chosen for its item, or the replacement of the word at the start
    /// of its list's span with the item's insertion text. It is outdated when it names another version than that of its list,
    /// and fails when the list has no such item.
    pub(crate) fn commit_of(&self, request: &FakeCommitRequest) -> Result<CompletionCommit, LanguageServiceError> {
        let FakeCommitRequest { snapshot, item, list, .. } = request;
        let item = *item;
        if list.as_ref().is_some_and(|latest| latest.version != snapshot.version()) {
            return Err(LanguageServiceError::Outdated);
        }
        let found = list.as_ref().and_then(|latest| latest.items.iter().find(|offered| offered.id == item));
        if let Some((_, edits, caret)) = self.commits.iter().rev().find(|(committed, _, _)| *committed == item) {
            if list.is_some() && found.is_none() {
                return Err(LanguageServiceError::Outdated);
            }
            return Ok(CompletionCommit { version: snapshot.version(), edits: edits.clone(), caret: *caret });
        }
        let found = found.ok_or_else(|| no_such_item(item))?;
        let start = list.as_ref().map(|latest| latest.span.start);
        let start = start.filter(|start| snapshot.is_character_boundary(*start) && *start <= snapshot.length()).ok_or_else(|| no_such_item(item))?;
        let word_length: usize = snapshot.chars_after(start).take_while(|character| is_name_character(*character)).map(char::len_utf8).sum();
        let text = match &found.insertion {
            CompletionInsertion::Text(text) => text.clone(),
            CompletionInsertion::Complex => found.display_text.clone(),
        };
        let edit = TextEdit::new(start..ByteOffset::new(start.get() + word_length), text);
        Ok(CompletionCommit { version: snapshot.version(), edits: vec![edit], caret: None })
    }

    /// Returns the item `item` of the latest list of the document numbered `document` or of its latest one for an input, if one of them has it.
    fn latest_item(&self, document: usize, item: CompletionItemId) -> Option<&CompletionItem> {
        let found = self.documents.get(document)?;
        found.latest_list.iter().chain(&found.latest_input_list).flat_map(|list| &list.items).find(|offered| offered.id == item)
    }
}

/// A document a [`FakeLanguageService`] opened, and what it was given since.
#[derive(Debug)]
pub(crate) struct FakeOpenedDocument {
    /// The path the document was opened with.
    pub(crate) path: PathBuf,
    /// The text the document was opened with.
    pub(crate) opened: TextSnapshot,
    /// Every later text, with the changes it came with, oldest first.
    pub(crate) updates: Vec<(TextSnapshot, Option<ChangedPlaces>)>,
    /// The list answered last for the document, which describe and commit calls refer to.
    pub(crate) latest_list: Option<CompletionList>,
    /// The list answered last for an input at a place of the document, which describe calls refer to as well.
    pub(crate) latest_input_list: Option<CompletionList>,
    /// Whether the document was dropped.
    pub(crate) is_closed: bool,
}

/// A kind of call a [`FakeLanguageService`]'s document receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FakeCallKind {
    /// [`LanguageDocument::classify`].
    Classify,
    /// [`LanguageDocument::count_references`].
    Count,
    /// [`LanguageDocument::find_callers`].
    Callers,
    /// [`LanguageDocument::highlight_symbol`].
    Highlight,
    /// [`LanguageDocument::inheritance_margin`].
    InheritanceMargin,
    /// [`LanguageDocument::describe_symbol`].
    DescribeSymbol,
    /// [`LanguageDocument::describe_call`].
    DescribeCall,
    /// [`LanguageDocument::format`].
    Format,
    /// [`LanguageDocument::find_quick_actions`].
    QuickActions,
    /// [`LanguageDocument::find_symbol_locations`].
    SymbolLocations,
    /// [`LanguageDocument::complete`].
    Complete,
    /// [`LanguageDocument::complete_input`].
    CompleteInput,
    /// [`LanguageDocument::describe_completion`].
    Describe,
    /// [`LanguageDocument::commit_completion`].
    Commit,
}

/// What a count call asked.
#[derive(Debug)]
pub(crate) struct FakeCountRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// Where the name begins.
    pub(crate) name: ByteOffset,
    /// The number after which counting may stop.
    pub(crate) limit: u32,
}

/// What a search for callers asked.
#[derive(Debug)]
pub(crate) struct FakeCallersRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// Where the name begins.
    pub(crate) name: ByteOffset,
    /// The projects to search.
    pub(crate) projects: Vec<PathBuf>,
}

/// What an inheritance margin call asked.
#[derive(Debug)]
pub(crate) struct FakeInheritanceRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The range of the text it asked about.
    pub(crate) range: Range<ByteOffset>,
    /// Whether it asked for the global imports in scope at the top of the document.
    pub(crate) global_imports: GlobalImports,
}

/// What a highlight call asked.
#[derive(Debug)]
pub(crate) struct FakeHighlightRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// Where the caret is.
    pub(crate) position: ByteOffset,
}

/// What a format call asked.
#[derive(Debug)]
pub(crate) struct FakeFormatRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// Which code it asked about.
    pub(crate) scope: FormattingScope,
    /// The white space that the editor uses.
    pub(crate) style: FormattingStyle,
}

/// What a call to organize imports asked.
#[derive(Debug)]
pub(crate) struct FakeOrganizeRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// What is done with the imports.
    pub(crate) action: ImportsAction,
}

/// What a call for the places of a rename asked.
#[derive(Debug)]
pub(crate) struct FakeRenamePlacesRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// What is renamed.
    pub(crate) target: RenameTarget,
}

/// What a call for the edits of a rename asked.
#[derive(Debug)]
pub(crate) struct FakeRenameRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// What is renamed.
    pub(crate) target: RenameTarget,
    /// The new name.
    pub(crate) new_name: String,
}

/// What a call for quick actions asked.
#[derive(Debug)]
pub(crate) struct FakeQuickActionsRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The selection it was made for.
    pub(crate) selection: Range<ByteOffset>,
}

/// What a call for the changes of a quick action asked.
#[derive(Debug)]
pub(crate) struct FakeQuickActionChangesRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The list that has the action.
    pub(crate) list: QuickActionListId,
    /// The action.
    pub(crate) action: QuickActionId,
}

/// What a describe symbol call asked.
#[derive(Debug)]
pub(crate) struct FakeInformationRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The place asked about.
    pub(crate) position: ByteOffset,
}

/// What a describe call asked.
#[derive(Debug)]
pub(crate) struct FakeCallRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The caret.
    pub(crate) caret: ByteOffset,
    /// The typed character.
    pub(crate) typed: Option<char>,
}

/// What a symbol location call asked.
#[derive(Debug)]
pub(crate) struct FakeSymbolLocationRequest {
    /// The text it was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The place asked about.
    pub(crate) position: ByteOffset,
    /// Which places were asked for.
    pub(crate) relation: SymbolRelation,
}

/// Returns the name that begins at `name` in `snapshot`.
fn name_at(snapshot: &TextSnapshot, name: ByteOffset) -> String {
    snapshot.chars_after(name).take_while(|character| is_name_character(*character)).collect()
}

/// One call a [`FakeLanguageService`]'s document received, of any kind, and how far it got.
#[derive(Debug)]
pub(crate) struct FakeCall<Request, Answer> {
    /// The number of the document the call was made on.
    pub(crate) document: usize,
    /// What the call asked.
    pub(crate) request: Request,
    /// The answer, once there is one and until the future gives it.
    pub(crate) answer: Option<Result<Answer, LanguageServiceError>>,
    /// Wakes the task that waits for the answer, once it has polled the future.
    pub(crate) waker: Option<Waker>,
    /// Whether the future gave its answer.
    pub(crate) is_delivered: bool,
    /// Whether the future was dropped.
    pub(crate) is_dropped: bool,
}

impl<Request, Answer> FakeCall<Request, Answer> {
    /// Creates the call `request` on the document numbered `document`, with `answer` ready when it is answered at once.
    pub(crate) const fn new(document: usize, request: Request, answer: Option<Result<Answer, LanguageServiceError>>) -> Self {
        Self { document, request, answer, waker: None, is_delivered: false, is_dropped: false }
    }

    /// Returns whether the call still waits for its answer, with its future kept.
    pub(crate) const fn is_pending(&self) -> bool {
        !self.is_delivered && !self.is_dropped
    }

    /// Returns whether the call's future was dropped before it gave its answer.
    pub(crate) const fn is_cancelled(&self) -> bool {
        self.is_dropped && !self.is_delivered
    }

    /// Gives the call `answer`, and returns the waker of the task waiting for it, if one is.
    pub(crate) fn give(&mut self, answer: Result<Answer, LanguageServiceError>) -> Option<Waker> {
        self.answer = Some(answer);
        self.waker.take()
    }
}

/// What a classify call asked.
#[derive(Debug)]
pub(crate) struct FakeClassifyRequest {
    /// The text the call was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The range the call asked for.
    pub(crate) range: Range<ByteOffset>,
}

/// What a complete call asked.
#[derive(Debug)]
pub(crate) struct FakeCompleteRequest {
    /// The text the call was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The caret the call gave.
    pub(crate) caret: ByteOffset,
    /// What made the editor ask.
    pub(crate) trigger: CompletionTrigger,
}

/// What a complete input call asked.
#[derive(Debug, Clone)]
pub struct FakeInputCompletion {
    /// The text of the document that the call was made for.
    pub snapshot: TextSnapshot,
    /// The place in the document where the input is completed.
    pub place: ByteOffset,
    /// The input.
    pub input: TextSnapshot,
    /// The caret in the input.
    pub caret: ByteOffset,
    /// What made the caller ask.
    pub trigger: CompletionTrigger,
}

/// What a commit call asked.
#[derive(Debug)]
pub(crate) struct FakeCommitRequest {
    /// The text the call was made for.
    pub(crate) snapshot: TextSnapshot,
    /// The item to commit.
    pub(crate) item: CompletionItemId,
    /// The document's latest list when the call was made.
    pub(crate) list: Option<CompletionList>,
    /// The character that committed the item, if one did.
    pub(crate) commit_character: Option<char>,
}

/// Returns the word around `caret` in `snapshot`: the letters, digits and underscores right before and after it.
fn word_around(snapshot: &TextSnapshot, caret: ByteOffset) -> Range<ByteOffset> {
    let before: usize = snapshot.chars_before(caret).take_while(|character| is_name_character(*character)).map(char::len_utf8).sum();
    let after: usize = snapshot.chars_after(caret).take_while(|character| is_name_character(*character)).map(char::len_utf8).sum();
    ByteOffset::new(caret.get().saturating_sub(before))..ByteOffset::new(caret.get().saturating_add(after))
}

/// Returns whether `character` can be part of a name: a letter, a digit or an underscore.
fn is_name_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Returns the failure for an item that is not in the latest list.
fn no_such_item(item: CompletionItemId) -> LanguageServiceError {
    LanguageServiceError::Failed { message: format!("no item {} in the latest completion list", item.get()) }
}

/// Wakes the task `waker` wakes, if there is one.
fn wake(waker: Option<Waker>) {
    if let Some(waker) = waker {
        waker.wake();
    }
}
