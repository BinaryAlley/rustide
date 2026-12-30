//! The [`LanguageDocument`] type.

use std::{
    future::{Future, ready},
    ops::Range,
    path::PathBuf,
    pin::Pin,
};

use rustide_syntax::ClassificationUpdate;
use rustide_text::{ByteOffset, ChangedPlaces, TextSnapshot};

use crate::{
    CallInformation, CallingMethod, CompletionCommit, CompletionDescription, CompletionItemId, CompletionList, CompletionTrigger, DocumentDiagnostics,
    EndedReferenceSearch, FormattedCode, FormattingScope, FormattingStyle, FormattingTrigger, GlobalImports, ImportsAction, InheritanceMarginItem,
    LanguageServiceError, OrganizedImports, QuickActionChanges, QuickActionId, QuickActionList, QuickActionListId, ReferenceCount, ReferenceSearch,
    RenameChanges, RenamePlaces, RenameTarget, SymbolHighlight, SymbolInformation, SymbolLocations, SymbolRelation, UnnecessaryCode,
};

/// The answer to [`LanguageDocument::classify`], which arrives later. Dropping it before it is ready cancels the
/// request.
pub type SemanticClassification = Pin<Box<dyn Future<Output = Result<ClassificationUpdate, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::complete`]: the list, or `None` when nothing is offered at the position, so the
/// list does not open. Dropping it before it is ready cancels the request.
pub type PendingCompletion = Pin<Box<dyn Future<Output = Result<Option<CompletionList>, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::describe_completion`]. Dropping it before it is ready cancels the request.
pub type PendingDescription = Pin<Box<dyn Future<Output = Result<CompletionDescription, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::commit_completion`]. Dropping it before it is ready cancels the request.
pub type PendingCommit = Pin<Box<dyn Future<Output = Result<CompletionCommit, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::count_references`]: the number, or `None` when nothing is declared at the place. Dropping it before it is ready cancels
/// the request.
pub type PendingReferenceCount = Pin<Box<dyn Future<Output = Result<Option<ReferenceCount>, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::find_callers`]. Dropping it before it is ready cancels the request.
pub type PendingCallers = Pin<Box<dyn Future<Output = Result<Vec<CallingMethod>, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::highlight_symbol`], in the order of the text and without overlaps. Dropping it before it is ready cancels the request.
pub type PendingHighlights = Pin<Box<dyn Future<Output = Result<Vec<SymbolHighlight>, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::describe_symbol`], or `None` where there is nothing to describe. Dropping it before it is ready cancels the request.
pub type PendingInformation = Pin<Box<dyn Future<Output = Result<Option<SymbolInformation>, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::describe_call`], or `None` where no call is known. Dropping it before it is ready cancels the request.
pub type PendingCallInformation = Pin<Box<dyn Future<Output = Result<Option<CallInformation>, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::inheritance_margin`]. Dropping it before it is ready cancels the request.
pub type PendingInheritanceMargin = Pin<Box<dyn Future<Output = Result<Vec<InheritanceMarginItem>, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::find_symbol_locations`]: the symbol and the places found, in order, none where there is no symbol or destination.
/// Dropping it before it is ready cancels the request.
pub type PendingSymbolLocations = Pin<Box<dyn Future<Output = Result<SymbolLocations, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::find_unnecessary_code`], in the order of the text; of two pieces that begin at the same place the longer one is first.
/// Dropping it before it is ready cancels the request.
pub type PendingUnnecessaryCode = Pin<Box<dyn Future<Output = Result<Vec<UnnecessaryCode>, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::find_diagnostics`]. Dropping it before it is ready cancels the request.
pub type PendingDiagnostics = Pin<Box<dyn Future<Output = Result<DocumentDiagnostics, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::format`]. Dropping it before it is ready cancels the request.
pub type PendingFormatting = Pin<Box<dyn Future<Output = Result<FormattedCode, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::organize_imports`]. Dropping it before it is ready cancels the request.
pub type PendingOrganizedImports = Pin<Box<dyn Future<Output = Result<OrganizedImports, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::find_quick_actions`]. Dropping it before it is ready cancels the request.
pub type PendingQuickActions = Pin<Box<dyn Future<Output = Result<QuickActionList, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::quick_action_changes`]. Dropping it before it is ready cancels the request.
pub type PendingQuickActionChanges = Pin<Box<dyn Future<Output = Result<QuickActionChanges, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::find_rename_places`]. Dropping it before it is ready cancels the request.
pub type PendingRenamePlaces = Pin<Box<dyn Future<Output = Result<RenamePlaces, LanguageServiceError>> + Send>>;

/// The answer to [`LanguageDocument::rename`]. Dropping it before it is ready cancels the request.
pub type PendingRename = Pin<Box<dyn Future<Output = Result<RenameChanges, LanguageServiceError>> + Send>>;

/// One open document, as a [`crate::LanguageService`] follows it. Dropping it tells the language service that the
/// document was closed.
pub trait LanguageDocument: Send {
    /// Tells that the document's text is now `snapshot`, made by `changes` from the version given before (to [`crate::LanguageService::open_document`] or to
    /// the last call), or by edits that are not known when `changes` is `None`. They name each place that changed by itself, as typing with several carets
    /// does, and the one range around all of them. Versions are given in order, each once.
    fn update(&mut self, snapshot: &TextSnapshot, changes: Option<ChangedPlaces>);

    /// Classifies `range` of `snapshot`, the version last given. The update the answer brings is for that version: its
    /// range covers `range`, and its spans are in order, do not overlap, and lie inside it. Text no span covers has no
    /// semantic classification, so the syntax pass's colors show there.
    ///
    /// The request runs while the returned future is kept; it does not need to be polled on any particular thread.
    fn classify(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> SemanticClassification;

    /// Returns a number that differs each time the service behind the document was started anew, so that what failed can be asked for again (SYNTAX-083). A
    /// service that never stops leaves the default.
    fn service_run(&self) -> u64 {
        0
    }

    /// Asks for the completion list at `caret` in `snapshot`, the version last given, because of `trigger`
    /// (specs/editor/completion-list.md). The language decides whether the list opens: it answers `None` where nothing
    /// is offered, such as in a comment or after a typed character that opens no list (COMPLETION-001 to COMPLETION-009).
    /// The editor asks when the user invokes the list, and when a character is typed that is not part of a name, or
    /// that starts one. A new list replaces the document's previous one, whose item identifiers then mean nothing.
    ///
    /// A language with no completion leaves the default, which answers `None`.
    fn complete(&mut self, snapshot: &TextSnapshot, caret: ByteOffset, trigger: CompletionTrigger) -> PendingCompletion {
        _ = (snapshot, caret, trigger);
        Box::pin(ready(Ok(None)))
    }

    /// Asks for the completion list at `caret` in `input`, a text that is in no document, as if it stood at `place` in `snapshot`, the version last given: a
    /// line of the Immediate window at the place where the program is paused (specs/debugger/immediate.md, IMMEDIATE-030 to IMMEDIATE-033). `trigger` tells
    /// what happened in `input`.
    ///
    /// The list has the version of `input`, its span is in that text, and each of its items is inserted as [`crate::CompletionInsertion::Text`]. It does not
    /// replace the document's previous list; [`Self::describe_completion`] describes the items of the latest list of either kind.
    ///
    /// A language that cannot do this leaves the default, which answers `None`.
    fn complete_input(
        &mut self,
        snapshot: &TextSnapshot,
        place: ByteOffset,
        input: &TextSnapshot,
        caret: ByteOffset,
        trigger: CompletionTrigger,
    ) -> PendingCompletion {
        _ = (snapshot, place, input, caret, trigger);
        Box::pin(ready(Ok(None)))
    }

    /// Counts the places where what is declared with the name at `name` in `snapshot`, the version last given, is used (specs/editor/reference-hints.md). It
    /// stops once there are more than `limit`. Counting can take long, so it must not hold up the other requests.
    ///
    /// A language that counts nothing leaves the default, which answers `None`.
    fn count_references(&mut self, snapshot: &TextSnapshot, name: ByteOffset, limit: u32) -> PendingReferenceCount {
        _ = (snapshot, name, limit);
        Box::pin(ready(Ok(None)))
    }

    /// Finds the methods of the projects whose files are `projects` that use the member declared with the name at `name` in `snapshot`, the version last given,
    /// in their own body and can be tests, each once for a project (REFHINT-033). It can take long, so it must not hold up the other requests.
    ///
    /// A language that finds none leaves the default, which answers an empty list.
    fn find_callers(&mut self, snapshot: &TextSnapshot, name: ByteOffset, projects: &[PathBuf]) -> PendingCallers {
        _ = (snapshot, name, projects);
        Box::pin(ready(Ok(Vec::new())))
    }

    /// Finds every place in `snapshot`, the version last given, that means the same as the name at `position`, which is in the name or directly behind it
    /// (specs/editor/symbol-highlights.md). The list is empty where there is no symbol.
    ///
    /// A language that marks nothing leaves the default, which answers an empty list.
    fn highlight_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingHighlights {
        _ = (snapshot, position);
        Box::pin(ready(Ok(Vec::new())))
    }

    /// Describes the symbol at `position` in `snapshot`, the version last given (specs/editor/symbol-information.md). The position is in a name, directly
    /// behind it, or before anything else that stands in the text, such as an operator. The range of the answer has the position in it or at its end.
    ///
    /// A language that describes nothing leaves the default, which answers `None`.
    fn describe_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingInformation {
        _ = (snapshot, position);
        Box::pin(ready(Ok(None)))
    }

    /// Describes the innermost call whose brackets `caret` stands in, in `snapshot`, the version last given (specs/editor/parameter-info.md). `typed` is the
    /// character that was typed just before the caret, if that is why the editor asks; one typed into a text or a comment asks for nothing. The editor asks
    /// on the typing path, for each bracket and comma, and drops the answer when it is not needed any more.
    ///
    /// A language that describes no calls leaves the default, which answers `None`.
    fn describe_call(&mut self, snapshot: &TextSnapshot, caret: ByteOffset, typed: Option<char>) -> PendingCallInformation {
        _ = (snapshot, caret, typed);
        Box::pin(ready(Ok(None)))
    }

    /// Asks for the declarations in `range` of `snapshot`, the version last given, that take part in an inheritance
    /// relationship, and what they are related to (specs/editor/inheritance-margin.md, INHERIT-030, INHERIT-031). A
    /// declaration is included when its name begins inside `range`; the global imports in scope at the top of the
    /// document are listed when `global_imports` is [`GlobalImports::Included`] and their place is inside `range`.
    ///
    /// A language whose declarations have no inheritance margin leaves the default, which answers an empty list.
    fn inheritance_margin(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>, global_imports: GlobalImports) -> PendingInheritanceMargin {
        _ = (snapshot, range, global_imports);
        Box::pin(ready(Ok(Vec::new())))
    }

    /// Finds the places that `relation` asks about for the symbol at `position` in `snapshot`, the version last given
    /// (specs/editor/go-to-definition.md). The position is in a name or directly behind it. The answer holds the short
    /// name of the symbol and its places, which have lines and columns counted from 1, columns in UTF-16 code units and
    /// the declaration's label; the places are empty where there is no symbol or no such place in source.
    ///
    /// A language that finds no such places leaves the default, which answers no symbol and no places.
    fn find_symbol_locations(&mut self, snapshot: &TextSnapshot, position: ByteOffset, relation: SymbolRelation) -> PendingSymbolLocations {
        _ = (snapshot, position, relation);
        Box::pin(ready(Ok(SymbolLocations::default())))
    }

    /// Begins to search the solution for everything that uses the symbol at `position` in `snapshot`, the version last given
    /// (specs/editor/find-all-references.md). The position is in a name or directly behind it. The search goes on when the text changes. It can take long, so
    /// it must not hold up the other requests.
    ///
    /// A language that finds no references leaves the default, whose search is over at once without a symbol.
    fn find_references(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> Box<dyn ReferenceSearch> {
        _ = (snapshot, position);
        Box::new(EndedReferenceSearch::without_symbol())
    }

    /// Finds the code of `snapshot`, the version last given, that does nothing, which the editor fades (SYNTAX-085 to SYNTAX-087). The whole text is analyzed
    /// for it, which can take long, so it must not hold up the other requests.
    ///
    /// A language that finds nothing unnecessary leaves the default, which answers an empty list.
    fn find_unnecessary_code(&mut self, snapshot: &TextSnapshot) -> PendingUnnecessaryCode {
        _ = snapshot;
        Box::pin(ready(Ok(Vec::new())))
    }

    /// Finds the errors, warnings and messages of `snapshot`, the version last given (specs/editor/diagnostics.md). Their places are inside `snapshot` and
    /// never inside a character. The whole text is analyzed for it, which can take long, so it must not hold up the other requests (DIAG-014).
    ///
    /// A language that finds nothing wrong leaves the default, which answers none.
    fn find_diagnostics(&mut self, snapshot: &TextSnapshot) -> PendingDiagnostics {
        _ = snapshot;
        Box::pin(ready(Ok(DocumentDiagnostics::default())))
    }

    /// Returns whether the language has a formatter, so that the user can ask for [`Self::format`] (FORMAT-001, FORMAT-012). The editor asks each time that
    /// it shows whether the commands are enabled, so the answer comes from memory.
    ///
    /// A language without a formatter leaves the default.
    fn has_formatter(&self) -> bool {
        false
    }

    /// Returns whether `trigger` formats code without the user asking for it, as the user's settings say now (FORMAT-010). The editor asks on the user
    /// interface thread right after the text has changed, so the answer comes from memory. When it is `true`, the editor calls [`Self::format`] for what was
    /// typed or pasted, and drops an earlier request for typing.
    ///
    /// A language that formats nothing by itself leaves the default.
    fn formats_after(&self, trigger: FormattingTrigger) -> bool {
        _ = trigger;
        false
    }

    /// Asks for the edits that format the code of `scope` in `snapshot`, the version last given, with the white space of `style`
    /// (specs/editor/formatting.md). The language decides what belongs to a character that was typed, and answers without edits where nothing has to change,
    /// such as in comments and strings. The edits are for `snapshot`, in order, do not overlap, and change nothing but spaces, tabs and line breaks: the
    /// editor puts them into the text without looking at them again.
    ///
    /// The default fails as unavailable, which only a language without a formatter leaves.
    fn format(&mut self, snapshot: &TextSnapshot, scope: FormattingScope, style: FormattingStyle) -> PendingFormatting {
        _ = (snapshot, scope, style);
        Box::pin(ready(Err(LanguageServiceError::Unavailable { reason: "the language has no formatter".to_owned() })))
    }

    /// Returns whether the language can remove and sort imports, so that the user can ask for [`Self::organize_imports`] (USINGS-002). The editor asks each
    /// time that it shows whether the commands are enabled, so the answer comes from memory.
    ///
    /// A language that cannot leaves the default.
    fn organizes_imports(&self) -> bool {
        false
    }

    /// Asks for the edits that do `action` with the imports of `snapshot`, the version last given (specs/editor/sort-usings.md). In which order the imports
    /// belong is the language's to know, as the user's settings say now. The edits are for `snapshot`, in order, do not overlap, and change nothing but
    /// imports, their comments and the empty lines beside them. The report names no more than the edits do.
    ///
    /// The default fails as unavailable, which only a language that cannot do this leaves.
    fn organize_imports(&mut self, snapshot: &TextSnapshot, action: ImportsAction) -> PendingOrganizedImports {
        _ = (snapshot, action);
        Box::pin(ready(Err(LanguageServiceError::Unavailable { reason: "the language cannot sort imports".to_owned() })))
    }

    /// Returns whether the language offers quick actions, so that the editor asks for them and the user can (QUICKACT-020). The editor asks each time that it
    /// shows whether the command is enabled, so the answer comes from memory.
    ///
    /// A language without quick actions leaves the default.
    fn has_quick_actions(&self) -> bool {
        false
    }

    /// Asks which quick actions there are in `snapshot`, the version last given, for `selection`, which is empty at the caret when nothing is selected
    /// (specs/editor/quick-actions.md). Fixes are those for the line on which the selection ends, refactorings those for the selection itself. Each action is
    /// in the list once, and the places of the diagnostics are inside `snapshot` and never inside a character. The list can be used until the next one is asked
    /// for or the text changes. A service has one such request at a time: a new one, for any of its documents, makes the one before it fail as outdated.
    ///
    /// The default fails as unavailable, which only a language without quick actions leaves.
    fn find_quick_actions(&mut self, snapshot: &TextSnapshot, selection: Range<ByteOffset>) -> PendingQuickActions {
        _ = (snapshot, selection);
        Box::pin(ready(Err(LanguageServiceError::Unavailable { reason: NO_QUICK_ACTIONS.to_owned() })))
    }

    /// Asks what `action` of the list `list`, which was made for `snapshot`, would change. Nothing is changed by that. A service has one such request at a time
    /// too.
    ///
    /// The default fails as unavailable, which only a language without quick actions leaves.
    fn quick_action_changes(&mut self, snapshot: &TextSnapshot, list: QuickActionListId, action: QuickActionId) -> PendingQuickActionChanges {
        _ = (snapshot, list, action);
        Box::pin(ready(Err(LanguageServiceError::Unavailable { reason: NO_QUICK_ACTIONS.to_owned() })))
    }

    /// Returns whether the language can rename symbols, so that the user can ask for it (RENAME-001). The editor asks each time that it shows whether the
    /// command is enabled, so the answer comes from memory.
    ///
    /// A language that cannot leaves the default.
    fn can_rename(&self) -> bool {
        false
    }

    /// Asks where the name stands that a rename of the symbol at `target` in `snapshot`, the version last given, would change (RENAME-026). The place asked
    /// about is among them, inside `snapshot` and never inside a character. A service has one such request at a time: a new one, for any of its documents,
    /// makes the one before it fail as outdated.
    ///
    /// The default fails as unavailable, which only a language that cannot rename leaves.
    fn find_rename_places(&mut self, snapshot: &TextSnapshot, target: RenameTarget) -> PendingRenamePlaces {
        _ = (snapshot, target);
        Box::pin(ready(Err(LanguageServiceError::Unavailable { reason: NO_RENAME.to_owned() })))
    }

    /// Asks for the edits that give the symbol at `target` in `snapshot`, the version last given, the name `new_name`, which has no white space around it and
    /// no sign that makes a keyword a name (RENAME-028). The edits are complete: they write that sign where it is needed. Nothing is changed by asking. A
    /// service has one such request at a time too, beside the one for the places.
    ///
    /// The default fails as unavailable, which only a language that cannot rename leaves.
    fn rename(&mut self, snapshot: &TextSnapshot, target: RenameTarget, new_name: &str) -> PendingRename {
        _ = (snapshot, target, new_name);
        Box::pin(ready(Err(LanguageServiceError::Unavailable { reason: NO_RENAME.to_owned() })))
    }

    /// Asks for the description of the item `item` of the latest completion list (COMPLETION-143 to COMPLETION-147).
    ///
    /// The default fails as unavailable, which only a language that offers no completion leaves.
    fn describe_completion(&mut self, item: CompletionItemId) -> PendingDescription {
        _ = item;
        Box::pin(ready(Err(LanguageServiceError::Unavailable { reason: NO_COMPLETION.to_owned() })))
    }

    /// Asks for the edits that commit the item `item` of the latest completion list, typed with `commit_character` when a
    /// character committed it; for items whose insertion is [`crate::CompletionInsertion::Complex`]. `snapshot` is the text
    /// that the list was asked for, which is not always the one last given: the edits are for that text, whatever was typed
    /// since, and the editor carries them forward (COMPLETION-183). For any other version the call is outdated.
    ///
    /// The default fails as unavailable, which only a language that offers no completion leaves.
    fn commit_completion(&mut self, snapshot: &TextSnapshot, item: CompletionItemId, commit_character: Option<char>) -> PendingCommit {
        _ = (snapshot, item, commit_character);
        Box::pin(ready(Err(LanguageServiceError::Unavailable { reason: NO_COMPLETION.to_owned() })))
    }
}

/// Why the default completion calls fail.
const NO_COMPLETION: &str = "the language offers no completion";

/// Why the default calls about a rename fail.
const NO_RENAME: &str = "the language cannot rename symbols";

/// Why the default calls about quick actions fail.
const NO_QUICK_ACTIONS: &str = "the language offers no quick actions";
