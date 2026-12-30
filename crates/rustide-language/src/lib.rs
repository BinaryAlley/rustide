//! The extension points of a language's services that understand the code: a language contributes a
//! [`LanguageService`], the editor opens a [`LanguageDocument`] for each document of the language, keeps it told of
//! every version, and asks it what the code means: the classifications of the second pass of coloring, the completion
//! list, and the edits that format it. A [`NewFilePlace`] tells a language what it needs to write the contents of a new
//! file.

mod call_information;
mod calling_method;
mod completion_commit;
mod completion_description;
mod completion_item;
mod completion_list;
mod completion_trigger;
mod diagnostic;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod formatted_code;
mod formatting_scope;
mod formatting_style;
mod formatting_trigger;
mod found_references;
mod global_imports;
mod inheritance_margin_item;
mod inheritance_place;
mod inheritance_relationship;
mod inheritance_target;
mod language_document;
mod language_service;
mod language_service_error;
mod new_file_place;
mod organized_imports;
mod quick_action;
mod quick_action_changes;
mod reference_count;
mod reference_search;
mod rename;
mod symbol_highlight;
mod symbol_information;
mod symbol_location;
mod unnecessary_code;
mod utf16_column;

pub use call_information::{CallInformation, CallOverload, CallParameter};
pub use calling_method::CallingMethod;
pub use completion_commit::CompletionCommit;
pub use completion_description::{CompletionDescription, DescriptionPart};
pub use completion_item::{Accessibility, CompletionInsertion, CompletionItem, CompletionItemId, CompletionItemKind};
pub use completion_list::CompletionList;
pub use completion_trigger::CompletionTrigger;
pub use diagnostic::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
pub use formatted_code::FormattedCode;
pub use formatting_scope::FormattingScope;
pub use formatting_style::FormattingStyle;
pub use formatting_trigger::FormattingTrigger;
pub use found_references::{DeclarationPlace, FoundReferences, ReferenceDefinition, ReferenceKind, ReferencePlace};
pub use global_imports::GlobalImports;
pub use inheritance_margin_item::InheritanceMarginItem;
pub use inheritance_place::InheritancePlace;
pub use inheritance_relationship::InheritanceRelationship;
pub use inheritance_target::InheritanceTarget;
pub use language_document::{
    LanguageDocument, PendingCallInformation, PendingCallers, PendingCommit, PendingCompletion, PendingDescription, PendingDiagnostics, PendingFormatting, PendingHighlights,
    PendingInformation, PendingInheritanceMargin, PendingOrganizedImports, PendingQuickActionChanges, PendingQuickActions, PendingReferenceCount,
    PendingRename, PendingRenamePlaces, PendingSymbolLocations, PendingUnnecessaryCode, SemanticClassification,
};
pub use language_service::LanguageService;
pub use language_service_error::LanguageServiceError;
pub use new_file_place::NewFilePlace;
pub use organized_imports::{ImportsAction, ImportsLeftUndone, ImportsReport, OrganizedImports};
pub use quick_action::{QuickAction, QuickActionDiagnostic, QuickActionId, QuickActionKind, QuickActionList, QuickActionListId};
pub use quick_action_changes::{ChangedFile, ChangedPlace, ChangedText, NewName, QuickActionChanges, QuickActionObstacle, Utf16Place};
pub use reference_count::ReferenceCount;
pub use reference_search::{EndedReferenceSearch, PendingReferenceSearchStep, ReferenceSearch, ReferenceSearchStep};
pub use rename::{
    RenameChanges, RenameConflict, RenameObstacle, RenameOverloads, RenamePlace, RenamePlaceKind, RenamePlaces, RenameTarget, RenameTypeFile, RenamedFile,
    RenamedSymbol,
};
pub use symbol_highlight::{SymbolHighlight, SymbolHighlightKind};
pub use symbol_information::{InformationSection, InformationSectionKind, SymbolInformation};
pub use symbol_location::{SymbolLocation, SymbolLocations, SymbolRelation};
pub use unnecessary_code::{UnnecessaryCode, UnnecessaryCodeKind};
pub use utf16_column::Utf16Column;
