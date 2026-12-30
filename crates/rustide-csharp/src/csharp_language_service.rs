//! The [`CSharpLanguageService`] type.

use std::{
    fmt::{self, Write as _},
    future::Future,
    ops::Range,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
};

use rustide_host_protocol::{
    CallingMethod as ProtocolCallingMethod, ClassifyOutcome, ClassifyRequest, CompletionCommitOutcome, CompletionCommitRequest, CompletionDescriptionOutcome,
    CompletionDescriptionRequest, CompletionEntry, CompletionEntryKind, CompletionInput, CompletionOutcome, CompletionRequest, CountReferencesOutcome,
    CountReferencesRequest, DescribeSymbolOutcome, DescribeSymbolRequest, DescriptionSection, DescriptionSectionKind, DiagnosticsOutcome, DiagnosticsRequest,
    DocumentChange, EntryAccessibility, FindCallersOutcome, FindCallersRequest, FindReferencesRequest, FormatOutcome, FormatRequest, HighlightKind,
    HighlightSymbolOutcome, HighlightSymbolRequest, HighlightedRange, InheritanceMarginItem as ProtocolInheritanceMarginItem, InheritanceMarginOutcome,
    InheritanceMarginRequest, InheritanceRelationship as ProtocolInheritanceRelationship, InheritanceTarget as ProtocolInheritanceTarget, MessageFromHost,
    MessageToHost, OrganizeUsingsRequest, ParameterInfoOutcome, ParameterInfoRequest, QuickActionChangesRequest, QuickActionsRequest, RenamePlacesRequest,
    RenameRequest, SymbolDescription, SymbolLocation, SymbolLocationOutcome, SymbolLocationRequest, SymbolRelation as ProtocolSymbolRelation,
    UnnecessaryCodeKind as ProtocolUnnecessaryCodeKind, UnnecessaryCodeOutcome, UnnecessaryCodeRequest, UnnecessaryRange, Utf16Offset,
};
use rustide_language::{
    Accessibility, CallingMethod, CompletionCommit, CompletionDescription, CompletionInsertion, CompletionItem, CompletionItemId, CompletionItemKind,
    CompletionList, CompletionTrigger, DescriptionPart, FormattingScope, FormattingStyle, FormattingTrigger, GlobalImports, ImportsAction, InformationSection,
    InformationSectionKind, InheritanceMarginItem, InheritancePlace, InheritanceRelationship, InheritanceTarget, LanguageDocument, LanguageService,
    LanguageServiceError, PendingCallInformation, PendingCallers, PendingCommit, PendingCompletion, PendingDescription, PendingDiagnostics, PendingFormatting,
    PendingHighlights, PendingInformation, PendingInheritanceMargin, PendingOrganizedImports, PendingQuickActionChanges, PendingQuickActions,
    PendingReferenceCount, PendingRename, PendingRenamePlaces, PendingSymbolLocations, PendingUnnecessaryCode, QuickActionId, QuickActionListId,
    ReferenceCount, ReferenceSearch, RenameTarget, SemanticClassification, SymbolHighlight, SymbolHighlightKind, SymbolInformation,
    SymbolLocation as LanguageSymbolLocation, SymbolLocations, SymbolRelation, UnnecessaryCode, UnnecessaryCodeKind, Utf16Column,
};
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, ChangedPlaces, LineIndex, TextBuffer, TextChange, TextEdit, TextSnapshot};
use rustide_workspace::{LanguageHostClient, PendingResponse, WorkspaceError};

use crate::{
    automatic_formatting::AutomaticFormatting,
    call_answer::call_information,
    csharp_reference_search::CSharpReferenceSearch,
    diagnostics_answer::document_diagnostics,
    edits_since_searches::EditsSinceSearches,
    embedded_coloring::EmbeddedColoring,
    formatting_answer::{formatted_code, scope_of, style_of},
    organize_usings_answer::{action_of, organized_imports},
    quick_actions_answer::{action_changes, action_list, action_of_host, list_of_host},
    rename_answer::{rename_changes, rename_places},
    single_request::{SingleAnswer, SingleRequest},
    using_order::UsingOrder,
};

/// The C# language services: the semantic pass of coloring (specs/editor/syntax-coloring.md), the completion list
/// (specs/editor/completion-list.md), the formatting of code (specs/editor/formatting.md) and the search for references
/// (specs/editor/find-all-references.md), all from the language host, which runs Roslyn.
///
/// Each open document is mirrored to the host through `host`, versions and all; classification answers come back in
/// the host's UTF-16 offsets and are turned into byte offsets of the version asked about.
#[derive(Debug, Clone)]
pub struct CSharpLanguageService {
    /// The language host.
    host: LanguageHostClient,
    /// Which languages inside of strings are colored.
    coloring: Arc<EmbeddedColoring>,
    /// What formats code without being asked.
    formatting: Arc<AutomaticFormatting>,
    /// In which order using directives belong.
    using_order: Arc<UsingOrder>,
    /// The edits of the open documents while references are searched.
    edits: EditsSinceSearches,
    /// The requests about quick actions.
    quick_actions: QuickActionRequests,
    /// The requests about a rename.
    renames: RenameRequests,
}

/// The requests about a rename that are under way, for all documents together (RENAME-033).
#[derive(Debug, Clone, Default)]
struct RenameRequests {
    /// The request for the places.
    places: SingleRequest,
    /// The request for the edits.
    edits: SingleRequest,
}

/// The requests about quick actions that are under way, for all documents together (QUICKACT-026).
#[derive(Debug, Clone, Default)]
struct QuickActionRequests {
    /// The request for a list.
    list: SingleRequest,
    /// The request for the changes of an action.
    changes: SingleRequest,
}

impl CSharpLanguageService {
    /// Creates the semantic pass, sending its requests to `host`. Regular expressions and JSON in strings are colored, and
    /// everything formats code that can.
    pub fn new(host: LanguageHostClient) -> Self {
        Self::with_settings(host, Arc::default(), Arc::default(), Arc::default())
    }

    /// Creates the semantic pass, sending its requests to `host`, which color the languages inside of strings that `coloring` says at the time.
    /// Code is formatted without being asked after what `formatting` says at the time, and using directives are sorted as `using_order` says then.
    pub(crate) fn with_settings(
        host: LanguageHostClient,
        coloring: Arc<EmbeddedColoring>,
        formatting: Arc<AutomaticFormatting>,
        using_order: Arc<UsingOrder>,
    ) -> Self {
        Self {
            host,
            coloring,
            formatting,
            using_order,
            edits: EditsSinceSearches::default(),
            quick_actions: QuickActionRequests::default(),
            renames: RenameRequests::default(),
        }
    }
}

impl LanguageService for CSharpLanguageService {
    fn open_document(&self, path: &Path, snapshot: &TextSnapshot) -> Box<dyn LanguageDocument> {
        self.host.open_document(path, snapshot);
        Box::new(CSharpLanguageDocument {
            host: self.host.clone(),
            coloring: Arc::clone(&self.coloring),
            formatting: Arc::clone(&self.formatting),
            using_order: Arc::clone(&self.using_order),
            edits: self.edits.clone(),
            quick_actions: self.quick_actions.clone(),
            renames: self.renames.clone(),
            path: path.to_owned(),
            previous: snapshot.clone(),
        })
    }
}

/// One C# document mirrored to the language host.
#[derive(Debug)]
struct CSharpLanguageDocument {
    /// The language host.
    host: LanguageHostClient,
    /// Which languages inside of strings are colored.
    coloring: Arc<EmbeddedColoring>,
    /// What formats code without being asked.
    formatting: Arc<AutomaticFormatting>,
    /// In which order using directives belong.
    using_order: Arc<UsingOrder>,
    /// The edits of the open documents while references are searched.
    edits: EditsSinceSearches,
    /// The requests about quick actions.
    quick_actions: QuickActionRequests,
    /// The requests about a rename.
    renames: RenameRequests,
    /// The document's file.
    path: PathBuf,
    /// The version of the text the host was last given.
    previous: TextSnapshot,
}

impl LanguageDocument for CSharpLanguageDocument {
    fn update(&mut self, snapshot: &TextSnapshot, changes: Option<ChangedPlaces>) {
        let whole = changes.as_ref().and_then(|known| self.document_change(snapshot, known.whole));
        self.edits.record(&self.path, &self.previous, snapshot, changes.filter(|_| whole.is_some()));
        match whole {
            Some(document_change) => self.host.change_document(&self.path, snapshot, vec![document_change]),
            None => self.host.open_document(&self.path, snapshot),
        }
        self.previous = snapshot.clone();
    }

    fn classify(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> SemanticClassification {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let start = utf16_offset(snapshot, range.start);
        let end = utf16_offset(snapshot, range.end);
        let (colorize_regular_expressions, colorize_json) = (self.coloring.colors_regular_expressions(), self.coloring.colors_json());
        let pending = self.host.request(|request_id| {
            MessageToHost::ClassifyRequest(ClassifyRequest { request_id, path, version, start, end, colorize_regular_expressions, colorize_json })
        });
        let snapshot = snapshot.clone();
        answer(pending, move |answered| {
            let MessageFromHost::ClassifyResponse(response) = answered else { return None };
            Some(match response.outcome {
                ClassifyOutcome::Classified { ranges } => Ok(update_of(&snapshot, range, &ranges)),
                ClassifyOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                ClassifyOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn service_run(&self) -> u64 {
        self.host.start_count()
    }

    fn complete(&mut self, snapshot: &TextSnapshot, caret: ByteOffset, trigger: CompletionTrigger) -> PendingCompletion {
        self.request_list(snapshot, caret, None, trigger)
    }

    fn complete_input(
        &mut self,
        snapshot: &TextSnapshot,
        place: ByteOffset,
        input: &TextSnapshot,
        caret: ByteOffset,
        trigger: CompletionTrigger,
    ) -> PendingCompletion {
        self.request_list(snapshot, place, Some((input, caret)), trigger)
    }

    fn count_references(&mut self, snapshot: &TextSnapshot, name: ByteOffset, limit: u32) -> PendingReferenceCount {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let position = utf16_offset(snapshot, name);
        let pending =
            self.host.request(|request_id| MessageToHost::CountReferencesRequest(CountReferencesRequest { request_id, path, version, position, limit }));
        answer(pending, |answered| {
            let MessageFromHost::CountReferencesResponse(response) = answered else { return None };
            Some(match response.outcome {
                CountReferencesOutcome::Completed { count, has_more } => Ok(count.map(|count| ReferenceCount { count, has_more })),
                CountReferencesOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                CountReferencesOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn find_callers(&mut self, snapshot: &TextSnapshot, name: ByteOffset, projects: &[PathBuf]) -> PendingCallers {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let position = utf16_offset(snapshot, name);
        let project_paths = projects.iter().map(|project| project.to_string_lossy().into_owned()).collect();
        let pending =
            self.host.request(|request_id| MessageToHost::FindCallersRequest(FindCallersRequest { request_id, path, version, position, project_paths }));
        answer(pending, |answered| {
            let MessageFromHost::FindCallersResponse(response) = answered else { return None };
            Some(match response.outcome {
                FindCallersOutcome::Completed { callers } => Ok(callers.into_iter().map(calling_method).collect()),
                FindCallersOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                FindCallersOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn highlight_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingHighlights {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let position = utf16_offset(snapshot, position);
        let pending = self.host.request(|request_id| MessageToHost::HighlightSymbolRequest(HighlightSymbolRequest { request_id, path, version, position }));
        let snapshot = snapshot.clone();
        answer(pending, move |answered| {
            let MessageFromHost::HighlightSymbolResponse(response) = answered else { return None };
            Some(match response.outcome {
                HighlightSymbolOutcome::Completed { highlights } => Ok(highlights.iter().filter_map(|found| highlight_of(&snapshot, found)).collect()),
                HighlightSymbolOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                HighlightSymbolOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn describe_symbol(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> PendingInformation {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let position = utf16_offset(snapshot, position);
        let pending = self.host.request(|request_id| MessageToHost::DescribeSymbolRequest(DescribeSymbolRequest { request_id, path, version, position }));
        let snapshot = snapshot.clone();
        answer(pending, move |answered| {
            let MessageFromHost::DescribeSymbolResponse(response) = answered else { return None };
            Some(match response.outcome {
                DescribeSymbolOutcome::Described { description } => Ok(description.and_then(|description| information_of(&snapshot, description))),
                DescribeSymbolOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                DescribeSymbolOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn describe_call(&mut self, snapshot: &TextSnapshot, caret: ByteOffset, typed: Option<char>) -> PendingCallInformation {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let position = utf16_offset(snapshot, caret);
        let ask = |request_id| MessageToHost::ParameterInfoRequest(ParameterInfoRequest { request_id, path, version, position, typed_character: typed });
        let pending = self.host.request(ask);
        let snapshot = snapshot.clone();
        answer(pending, move |answered| {
            let MessageFromHost::ParameterInfoResponse(response) = answered else { return None };
            Some(match response.outcome {
                ParameterInfoOutcome::Described { call } => Ok(call.and_then(|call| call_information(&snapshot, call))),
                ParameterInfoOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                ParameterInfoOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn inheritance_margin(&mut self, snapshot: &TextSnapshot, range: Range<ByteOffset>, global_imports: GlobalImports) -> PendingInheritanceMargin {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let start = utf16_offset(snapshot, range.start);
        let end = utf16_offset(snapshot, range.end);
        let include_global_imports = global_imports == GlobalImports::Included;
        let pending = self.host.request(|request_id| {
            MessageToHost::InheritanceMarginRequest(InheritanceMarginRequest { request_id, path, version, start, end, include_global_imports })
        });
        answer(pending, |answered| {
            let MessageFromHost::InheritanceMarginResponse(response) = answered else { return None };
            Some(match response.outcome {
                InheritanceMarginOutcome::Completed { items } => Ok(items.into_iter().filter_map(inheritance_item_of).collect()),
                InheritanceMarginOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                InheritanceMarginOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn find_symbol_locations(&mut self, snapshot: &TextSnapshot, position: ByteOffset, relation: SymbolRelation) -> PendingSymbolLocations {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let position = utf16_offset(snapshot, position);
        let relation = match relation {
            SymbolRelation::Definition => ProtocolSymbolRelation::Definition,
            SymbolRelation::Base => ProtocolSymbolRelation::Base,
            SymbolRelation::Implementation => ProtocolSymbolRelation::Implementation,
        };
        let pending =
            self.host.request(|request_id| MessageToHost::SymbolLocationRequest(SymbolLocationRequest { request_id, path, version, position, relation }));
        answer(pending, |answered| {
            let MessageFromHost::SymbolLocationResponse(response) = answered else { return None };
            Some(match response.outcome {
                SymbolLocationOutcome::Completed { symbol, locations } => {
                    Ok(SymbolLocations { symbol, locations: locations.into_iter().map(location_of).collect() })
                }
                SymbolLocationOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                SymbolLocationOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn find_references(&mut self, snapshot: &TextSnapshot, position: ByteOffset) -> Box<dyn ReferenceSearch> {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let position = utf16_offset(snapshot, position);
        let edits = self.edits.begin();
        let answers =
            self.host.request_answers(|request_id| MessageToHost::FindReferencesRequest(FindReferencesRequest { request_id, path, version, position }));
        Box::new(CSharpReferenceSearch::new(self.host.clone(), answers, edits))
    }

    fn find_unnecessary_code(&mut self, snapshot: &TextSnapshot) -> PendingUnnecessaryCode {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let pending = self.host.request(|request_id| MessageToHost::UnnecessaryCodeRequest(UnnecessaryCodeRequest { request_id, path, version }));
        let snapshot = snapshot.clone();
        answer(pending, move |answered| {
            let MessageFromHost::UnnecessaryCodeResponse(response) = answered else { return None };
            Some(match response.outcome {
                UnnecessaryCodeOutcome::Completed { ranges } => Ok(ranges.iter().filter_map(|found| unnecessary_code_of(&snapshot, found)).collect()),
                UnnecessaryCodeOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                UnnecessaryCodeOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn find_diagnostics(&mut self, snapshot: &TextSnapshot) -> PendingDiagnostics {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let pending = self.host.request(|request_id| MessageToHost::DiagnosticsRequest(DiagnosticsRequest { request_id, path, version }));
        let snapshot = snapshot.clone();
        answer(pending, move |answered| {
            let MessageFromHost::DiagnosticsResponse(response) = answered else { return None };
            Some(match response.outcome {
                DiagnosticsOutcome::Completed { diagnostics, omitted_count, is_syntax_only } => {
                    Ok(document_diagnostics(&snapshot, diagnostics, omitted_count, is_syntax_only))
                }
                DiagnosticsOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                DiagnosticsOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn has_formatter(&self) -> bool {
        true
    }

    fn formats_after(&self, trigger: FormattingTrigger) -> bool {
        self.formatting.formats_after(trigger)
    }

    fn format(&mut self, snapshot: &TextSnapshot, scope: FormattingScope, style: FormattingStyle) -> PendingFormatting {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let (scope, style) = (scope_of(snapshot, &scope), style_of(style));
        let pending = self.host.request(|request_id| MessageToHost::FormatRequest(FormatRequest { request_id, path, version, scope, style }));
        let snapshot = snapshot.clone();
        answer(pending, move |answered| {
            let MessageFromHost::FormatResponse(response) = answered else { return None };
            Some(match response.outcome {
                FormatOutcome::Formatted { edits } => formatted_code(&snapshot, edits),
                FormatOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                FormatOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn organizes_imports(&self) -> bool {
        true
    }

    fn organize_imports(&mut self, snapshot: &TextSnapshot, action: ImportsAction) -> PendingOrganizedImports {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let action = action_of(action);
        let (system_first, separate_groups) = (self.using_order.puts_system_first(), self.using_order.separates_groups());
        let pending = self.host.request(|request_id| {
            MessageToHost::OrganizeUsingsRequest(OrganizeUsingsRequest { request_id, path, version, action, system_first, separate_groups })
        });
        let snapshot = snapshot.clone();
        answer(pending, move |answered| {
            let MessageFromHost::OrganizeUsingsResponse(response) = answered else { return None };
            Some(organized_imports(&snapshot, action, response.outcome))
        })
    }

    fn has_quick_actions(&self) -> bool {
        true
    }

    fn find_quick_actions(&mut self, snapshot: &TextSnapshot, selection: Range<ByteOffset>) -> PendingQuickActions {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let (start, end) = (utf16_offset(snapshot, selection.start), utf16_offset(snapshot, selection.end));
        let pending = self
            .quick_actions
            .list
            .start(|| self.host.request(|request_id| MessageToHost::QuickActionsRequest(QuickActionsRequest { request_id, path, version, start, end })));
        let snapshot = snapshot.clone();
        single_answer(pending, move |answered| {
            let MessageFromHost::QuickActionsResponse(response) = answered else { return None };
            Some(action_list(&snapshot, response.outcome))
        })
    }

    fn quick_action_changes(&mut self, snapshot: &TextSnapshot, list: QuickActionListId, action: QuickActionId) -> PendingQuickActionChanges {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let (list, action) = (list_of_host(list), action_of_host(action));
        let pending = self.quick_actions.changes.start(|| {
            self.host.request(|request_id| {
                MessageToHost::QuickActionChangesRequest(QuickActionChangesRequest { request_id, path, version, list, action, fix_all: None })
            })
        });
        let (snapshot, own_path) = (snapshot.clone(), self.path.clone());
        single_answer(pending, move |answered| {
            let MessageFromHost::QuickActionChangesResponse(response) = answered else { return None };
            Some(action_changes(&own_path, &snapshot, response.outcome))
        })
    }

    fn can_rename(&self) -> bool {
        true
    }

    fn find_rename_places(&mut self, snapshot: &TextSnapshot, target: RenameTarget) -> PendingRenamePlaces {
        let pending = self.renames.places.start(|| {
            self.host.request(|request_id| {
                MessageToHost::RenamePlacesRequest(RenamePlacesRequest {
                    request_id,
                    path: self.path.to_string_lossy().into_owned(),
                    version: snapshot.version().get(),
                    position: utf16_offset(snapshot, target.position),
                    include_overloads: target.has_overloads,
                    include_comments: target.has_comments,
                    include_strings: target.has_strings,
                })
            })
        });
        let (snapshot, own_path) = (snapshot.clone(), self.path.clone());
        single_answer(pending, move |answered| {
            let MessageFromHost::RenamePlacesResponse(response) = answered else { return None };
            Some(rename_places(&own_path, (&snapshot, target.position), response.outcome))
        })
    }

    fn rename(&mut self, snapshot: &TextSnapshot, target: RenameTarget, new_name: &str) -> PendingRename {
        let pending = self.renames.edits.start(|| {
            self.host.request(|request_id| {
                MessageToHost::RenameRequest(RenameRequest {
                    request_id,
                    path: self.path.to_string_lossy().into_owned(),
                    version: snapshot.version().get(),
                    position: utf16_offset(snapshot, target.position),
                    include_overloads: target.has_overloads,
                    include_comments: target.has_comments,
                    include_strings: target.has_strings,
                    new_name: new_name.to_owned(),
                })
            })
        });
        let (snapshot, own_path) = (snapshot.clone(), self.path.clone());
        single_answer(pending, move |answered| {
            let MessageFromHost::RenameResponse(response) = answered else { return None };
            Some(rename_changes(&own_path, &snapshot, response.outcome))
        })
    }

    fn describe_completion(&mut self, item: CompletionItemId) -> PendingDescription {
        let path = self.path.to_string_lossy().into_owned();
        let entry_id = item.get();
        let pending = self.host.request(|request_id| MessageToHost::CompletionDescriptionRequest(CompletionDescriptionRequest { request_id, path, entry_id }));
        answer(pending, |answered| {
            let MessageFromHost::CompletionDescriptionResponse(response) = answered else { return None };
            Some(match response.outcome {
                CompletionDescriptionOutcome::Described { parts } => Ok(CompletionDescription { parts: parts_of(parts) }),
                CompletionDescriptionOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                CompletionDescriptionOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    fn commit_completion(&mut self, snapshot: &TextSnapshot, item: CompletionItemId, commit_character: Option<char>) -> PendingCommit {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let entry_id = item.get();
        let pending = self
            .host
            .request(|request_id| MessageToHost::CompletionCommitRequest(CompletionCommitRequest { request_id, path, version, entry_id, commit_character }));
        let snapshot = snapshot.clone();
        answer(pending, move |answered| {
            let MessageFromHost::CompletionCommitResponse(response) = answered else { return None };
            Some(match response.outcome {
                CompletionCommitOutcome::Committed { edits, caret } => commit_of(&snapshot, &edits, caret),
                CompletionCommitOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                CompletionCommitOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }
}

/// Waits for `pending` and turns the host's answer into a result with `outcome`, which returns `None` for a message
/// that is not the expected response.
pub(crate) fn answer<Output: Send + 'static>(
    pending: PendingResponse,
    outcome: impl FnOnce(MessageFromHost) -> Option<Result<Output, LanguageServiceError>> + Send + 'static,
) -> Pin<Box<dyn Future<Output = Result<Output, LanguageServiceError>> + Send>> {
    Box::pin(async move { result_of(pending.await, outcome) })
}

/// Does what [`answer`] does for a request of which there is one at a time. It fails as outdated when a later one has taken its place.
fn single_answer<Output: Send + 'static>(
    pending: SingleAnswer,
    outcome: impl FnOnce(MessageFromHost) -> Option<Result<Output, LanguageServiceError>> + Send + 'static,
) -> Pin<Box<dyn Future<Output = Result<Output, LanguageServiceError>> + Send>> {
    Box::pin(async move { pending.await.map_or(Err(LanguageServiceError::Outdated), |answered| result_of(answered, outcome)) })
}

/// Turns what the host `answered` into a result with `outcome`, which returns `None` for a message that is not the expected response.
fn result_of<Output>(
    answered: Result<MessageFromHost, WorkspaceError>,
    outcome: impl FnOnce(MessageFromHost) -> Option<Result<Output, LanguageServiceError>>,
) -> Result<Output, LanguageServiceError> {
    match answered {
        Ok(message) => {
            let kind = message_kind(&message);
            outcome(message).unwrap_or_else(|| Err(LanguageServiceError::Unavailable { reason: format!("the host answered with {kind}") }))
        }
        Err(error) => Err(LanguageServiceError::Unavailable { reason: error.to_string() }),
    }
}

/// Returns the name of the kind of `message`, at the same cost however much is in it.
fn message_kind(message: &MessageFromHost) -> String {
    let mut kind = FirstWord::default();
    match write!(kind, "{message:?}") {
        // An error only says that there was more than the first word.
        Ok(()) | Err(fmt::Error) => kind.0,
    }
}

/// Keeps the first word of what is written to it and refuses the rest, which ends the writing.
#[derive(Debug, Default)]
struct FirstWord(String);

impl fmt::Write for FirstWord {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let word = text.split(|character: char| !character.is_alphanumeric()).next().unwrap_or_default();
        self.0.push_str(word);
        if word.len() == text.len() { Ok(()) } else { Err(fmt::Error) }
    }
}

/// Returns the shared classification named `name`, or `None` for a name Rustide does not know.
fn known_classification(name: &str) -> Option<Classification> {
    Classification::WELL_KNOWN.iter().copied().find(|known| known.name() == name)
}

/// Returns the completion list the host's answer makes for `snapshot`: the span from `start` to `end` in byte offsets
/// and the entries as items; fails when the span does not fit the text.
fn list_of(
    snapshot: &TextSnapshot,
    start: Utf16Offset,
    end: Utf16Offset,
    entries: Vec<CompletionEntry>,
    is_suggestion_mode_required: bool,
) -> Result<CompletionList, LanguageServiceError> {
    let span = byte_range(snapshot, start, end)
        .ok_or_else(|| LanguageServiceError::Failed { message: format!("the host's word {start}..{end} does not fit the text") })?;
    Ok(CompletionList { version: snapshot.version(), span, items: entries.into_iter().map(item_of).collect(), is_suggestion_mode_required })
}

/// Returns the range from `start` to `end` of `snapshot` in byte offsets, or `None` when it is inverted or past the
/// text.
fn byte_range(snapshot: &TextSnapshot, start: Utf16Offset, end: Utf16Offset) -> Option<Range<ByteOffset>> {
    let length = snapshot.utf16_of(snapshot.length());
    let (start, end) = (usize::try_from(start.get()).ok()?, usize::try_from(end.get()).ok()?);
    (start <= end && end <= length).then(|| snapshot.offset_of_utf16(start)..snapshot.offset_of_utf16(end))
}

/// Returns the place in `snapshot` that the host `found`, or `None` when it does not fit the text: past the end, inverted, or inside a character.
fn highlight_of(snapshot: &TextSnapshot, found: &HighlightedRange) -> Option<SymbolHighlight> {
    let range = exact_range(snapshot, found.start, found.end)?;
    let kind = match found.kind {
        HighlightKind::Definition => SymbolHighlightKind::Definition,
        HighlightKind::Reference => SymbolHighlightKind::Reference,
    };
    Some(SymbolHighlight { range, kind })
}

/// Returns the range from `start` to `end` of `snapshot` in byte offsets, or `None` when it does not fit the text: past the end, inverted, or inside a
/// character.
pub(crate) fn exact_range(snapshot: &TextSnapshot, start: Utf16Offset, end: Utf16Offset) -> Option<Range<ByteOffset>> {
    byte_range(snapshot, start, end).filter(|range| utf16_offset(snapshot, range.start) == start && utf16_offset(snapshot, range.end) == end)
}

/// Returns the piece of `snapshot` that the host `found`, or `None` when it does not fit the text: past the end, empty, or cutting a character (SYNTAX-092).
fn unnecessary_code_of(snapshot: &TextSnapshot, found: &UnnecessaryRange) -> Option<UnnecessaryCode> {
    let end = Utf16Offset::new(found.start.get().checked_add(found.length)?);
    let range = exact_range(snapshot, found.start, end).filter(|range| !range.is_empty())?;
    let kind = match found.kind {
        ProtocolUnnecessaryCodeKind::UnusedUsing => UnnecessaryCodeKind::UnusedUsing,
        ProtocolUnnecessaryCodeKind::RedundantCast => UnnecessaryCodeKind::RedundantCast,
        ProtocolUnnecessaryCodeKind::UnneededThis => UnnecessaryCodeKind::UnneededThis,
        ProtocolUnnecessaryCodeKind::UnreachableStatement => UnnecessaryCodeKind::UnreachableStatement,
    };
    Some(UnnecessaryCode { range, kind })
}

/// Returns the item the host's `item` describes, or `None` when its line cannot exist (line 0).
fn inheritance_item_of(item: ProtocolInheritanceMarginItem) -> Option<InheritanceMarginItem> {
    let line = usize::try_from(item.line.checked_sub(1)?).ok()?;
    let targets = item.targets.into_iter().map(inheritance_target_of).collect();
    Some(InheritanceMarginItem { line: LineIndex::new(line), name: item.name, kind: kind_of(item.kind), title: item.title, targets })
}

/// Returns the target the host's `target` describes. A place that is missing or starts before line 1 or column 1 leaves
/// the target unplaceable.
fn inheritance_target_of(target: ProtocolInheritanceTarget) -> InheritanceTarget {
    let place = match (target.path, target.line, target.column) {
        (Some(path), Some(line), Some(column)) => line.checked_sub(1).zip(column.checked_sub(1)).and_then(|(line, column)| {
            Some(InheritancePlace { path: path.into(), line: LineIndex::new(usize::try_from(line).ok()?), column: Utf16Column::new(column) })
        }),
        _ => None,
    };
    InheritanceTarget { relationship: inheritance_relationship_of(target.relationship), name: target.name, kind: kind_of(target.kind), place }
}

/// Returns the relationship that the host's `relationship` names.
const fn inheritance_relationship_of(relationship: ProtocolInheritanceRelationship) -> InheritanceRelationship {
    match relationship {
        ProtocolInheritanceRelationship::ImplementedInterface => InheritanceRelationship::ImplementedInterface,
        ProtocolInheritanceRelationship::BaseType => InheritanceRelationship::BaseType,
        ProtocolInheritanceRelationship::DerivedType => InheritanceRelationship::DerivedType,
        ProtocolInheritanceRelationship::InheritedInterface => InheritanceRelationship::InheritedInterface,
        ProtocolInheritanceRelationship::ImplementingType => InheritanceRelationship::ImplementingType,
        ProtocolInheritanceRelationship::ImplementedMember => InheritanceRelationship::ImplementedMember,
        ProtocolInheritanceRelationship::OverriddenMember => InheritanceRelationship::OverriddenMember,
        ProtocolInheritanceRelationship::OverridingMember => InheritanceRelationship::OverridingMember,
        ProtocolInheritanceRelationship::ImplementingMember => InheritanceRelationship::ImplementingMember,
        ProtocolInheritanceRelationship::InheritedImport => InheritanceRelationship::InheritedImport,
    }
}

/// Returns what the host's `description` tells about a name in `snapshot`, or `None` when the name's place does not fit the text.
fn information_of(snapshot: &TextSnapshot, description: SymbolDescription) -> Option<SymbolInformation> {
    let range = exact_range(snapshot, description.start, description.end)?;
    let section_of = |section: DescriptionSection| InformationSection {
        kind: match section.kind {
            DescriptionSectionKind::Signature => InformationSectionKind::Signature,
            DescriptionSectionKind::Documentation => InformationSectionKind::Documentation,
            DescriptionSectionKind::Remarks => InformationSectionKind::Remarks,
            DescriptionSectionKind::More => InformationSectionKind::More,
        },
        parts: parts_of(section.parts),
    };
    Some(SymbolInformation {
        range,
        kind: description.entry_kind.map(kind_of),
        accessibility: description.accessibility.map(accessibility_of),
        sections: description.sections.into_iter().map(section_of).collect(),
    })
}

/// Returns the pieces of a description that the host's `parts` are; a classification that is not a known one makes plain text.
pub(crate) fn parts_of(parts: Vec<rustide_host_protocol::DescriptionPart>) -> Vec<DescriptionPart> {
    let part_of = |part: rustide_host_protocol::DescriptionPart| DescriptionPart {
        classification: part.classification.as_deref().and_then(known_classification),
        text: part.text,
    };
    parts.into_iter().map(part_of).collect()
}

/// Returns the place the host's `location` names; a classification in its code that is not a known one makes plain text (GODEF-015).
fn location_of(location: SymbolLocation) -> LanguageSymbolLocation {
    LanguageSymbolLocation {
        path: PathBuf::from(location.path),
        start_line: location.start_line,
        start_column: location.start_column,
        end_line: location.end_line,
        end_column: location.end_column,
        code: parts_of(location.code),
    }
}

/// Returns the completion item the host's `entry` describes.
fn item_of(entry: CompletionEntry) -> CompletionItem {
    CompletionItem {
        id: CompletionItemId::new(entry.id),
        display_text: entry.display_text,
        display_suffix: entry.display_suffix,
        secondary_text: entry.secondary_text,
        filter_text: entry.filter_text,
        sort_text: entry.sort_text,
        kind: kind_of(entry.kind),
        accessibility: accessibility_of(entry.accessibility),
        is_from_unimported_namespace: entry.is_from_unimported_namespace,
        is_preselected: entry.is_preselected,
        insertion: entry.insertion_text.map_or(CompletionInsertion::Complex, CompletionInsertion::Text),
    }
}

/// Returns the method that the host's `caller` is.
fn calling_method(caller: ProtocolCallingMethod) -> CallingMethod {
    let ProtocolCallingMethod { project_path, type_name, method_name } = caller;
    CallingMethod { project_path: PathBuf::from(project_path), type_name, method_name }
}

/// Returns the accessibility that the host's `accessibility` names.
const fn accessibility_of(accessibility: EntryAccessibility) -> Accessibility {
    match accessibility {
        EntryAccessibility::Public => Accessibility::Public,
        EntryAccessibility::Protected => Accessibility::Protected,
        EntryAccessibility::Internal => Accessibility::Internal,
        EntryAccessibility::Private => Accessibility::Private,
    }
}

/// Returns the item kind of the host's entry kind `kind`.
pub(crate) const fn kind_of(kind: CompletionEntryKind) -> CompletionItemKind {
    match kind {
        CompletionEntryKind::Namespace => CompletionItemKind::Namespace,
        CompletionEntryKind::Class => CompletionItemKind::Class,
        CompletionEntryKind::Structure => CompletionItemKind::Structure,
        CompletionEntryKind::Interface => CompletionItemKind::Interface,
        CompletionEntryKind::Enum => CompletionItemKind::Enum,
        CompletionEntryKind::Delegate => CompletionItemKind::Delegate,
        CompletionEntryKind::Constant => CompletionItemKind::Constant,
        CompletionEntryKind::Field => CompletionItemKind::Field,
        CompletionEntryKind::Event => CompletionItemKind::Event,
        CompletionEntryKind::Property => CompletionItemKind::Property,
        CompletionEntryKind::Method => CompletionItemKind::Method,
        CompletionEntryKind::ExtensionMethod => CompletionItemKind::ExtensionMethod,
        CompletionEntryKind::LocalOrParameter => CompletionItemKind::LocalOrParameter,
        CompletionEntryKind::Keyword => CompletionItemKind::Keyword,
        CompletionEntryKind::Snippet => CompletionItemKind::Snippet,
        CompletionEntryKind::EnumMember => CompletionItemKind::EnumMember,
        CompletionEntryKind::Other => CompletionItemKind::Other,
    }
}

/// Returns the commit the host's `edits` and `caret` make for `snapshot`, in byte offsets; fails when the edits do not
/// fit the text or overlap, or the caret is past the edited text.
fn commit_of(snapshot: &TextSnapshot, edits: &[DocumentChange], caret: Option<Utf16Offset>) -> Result<CompletionCommit, LanguageServiceError> {
    let unfit = || LanguageServiceError::Failed { message: "the host's edits do not fit the text".to_owned() };
    let edits = edits
        .iter()
        .map(|edit| byte_range(snapshot, edit.start, edit.end).map(|range| TextEdit::new(range, edit.text.clone())))
        .collect::<Option<Vec<TextEdit>>>()
        .ok_or_else(unfit)?;
    let edited = TextBuffer::new(&snapshot.to_text()).apply(&edits).map_err(|_| unfit())?;
    let caret = caret
        .map(|caret| {
            let units = usize::try_from(caret.get()).map_err(|_| unfit())?;
            if units > edited.utf16_of(edited.length()) {
                return Err(LanguageServiceError::Failed { message: format!("the host's caret {caret} is past the edited text") });
            }
            Ok(edited.offset_of_utf16(units))
        })
        .transpose()?;
    Ok(CompletionCommit { version: snapshot.version(), edits, caret })
}

impl CSharpLanguageDocument {
    /// Asks the host for the completion list at `position` in `snapshot`, or for that of `input`, a text with its caret, as if it stood there. The list belongs
    /// to the text that is completed.
    fn request_list(
        &self,
        snapshot: &TextSnapshot,
        position: ByteOffset,
        input: Option<(&TextSnapshot, ByteOffset)>,
        trigger: CompletionTrigger,
    ) -> PendingCompletion {
        let path = self.path.to_string_lossy().into_owned();
        let version = snapshot.version().get();
        let position = utf16_offset(snapshot, position);
        let trigger = match trigger {
            CompletionTrigger::Invoked => rustide_host_protocol::CompletionTrigger::Invoked,
            CompletionTrigger::Typed(character) => rustide_host_protocol::CompletionTrigger::Typed { character },
        };
        let completed = input.map_or(snapshot, |(text, _)| text).clone();
        let input = input.map(|(text, caret)| CompletionInput { text: text.to_text(), caret: utf16_offset(text, caret) });
        let pending =
            self.host.request(|request_id| MessageToHost::CompletionRequest(CompletionRequest { request_id, path, version, position, trigger, input }));
        answer(pending, move |answered| {
            let MessageFromHost::CompletionResponse(response) = answered else { return None };
            Some(match response.outcome {
                CompletionOutcome::Completed { entries, .. } if entries.is_empty() => Ok(None),
                CompletionOutcome::Completed { start, end, entries, is_suggestion_mode_required } => {
                    list_of(&completed, start, end, entries, is_suggestion_mode_required).map(Some)
                }
                CompletionOutcome::Cancelled => Err(LanguageServiceError::Outdated),
                CompletionOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
            })
        })
    }

    /// Returns `change`, which made `snapshot` from the previous text, in the host's UTF-16 terms; `None` when it does not
    /// fit the texts.
    fn document_change(&self, snapshot: &TextSnapshot, change: TextChange) -> Option<DocumentChange> {
        let text = snapshot.text_in(change.start..change.new_end).ok()?.into_owned();
        (change.old_end <= self.previous.length()).then(|| DocumentChange {
            start: utf16_offset(&self.previous, change.start),
            end: utf16_offset(&self.previous, change.old_end),
            text,
        })
    }
}

impl Drop for CSharpLanguageDocument {
    fn drop(&mut self) {
        self.edits.forget(&self.path);
        self.host.close_document(&self.path);
    }
}

/// Returns `offset` of `snapshot` in UTF-16 code units, as the host counts.
pub(crate) fn utf16_offset(snapshot: &TextSnapshot, offset: ByteOffset) -> Utf16Offset {
    Utf16Offset::new(u32::try_from(snapshot.utf16_of(offset)).unwrap_or(u32::MAX))
}

/// Returns the update the host's `ranges` make for `range` of `snapshot`: the ranges in byte offsets, cut to `range`,
/// without those whose classification is not a known one.
fn update_of(snapshot: &TextSnapshot, range: Range<ByteOffset>, ranges: &[rustide_host_protocol::ClassifiedRange]) -> ClassificationUpdate {
    let spans = ranges
        .iter()
        .filter_map(|found| {
            let classification = known_classification(&found.classification)?;
            let start_units = usize::try_from(found.start.get()).ok()?;
            let end_units = start_units.saturating_add(usize::try_from(found.length).ok()?);
            let start = snapshot.offset_of_utf16(start_units).max(range.start);
            let end = snapshot.offset_of_utf16(end_units).min(range.end);
            (start < end).then_some(ClassifiedSpan { range: start..end, classification })
        })
        .collect();
    ClassificationUpdate { range, spans }
}

#[cfg(test)]
#[path = "../tests/unit/csharp_language_service.rs"]
mod tests;
