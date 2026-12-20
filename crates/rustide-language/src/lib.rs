//! The extension points of a language's services that understand the code: a language contributes a
//! [`LanguageService`], the editor opens a [`LanguageDocument`] for each document of the language, keeps it told of
//! every version, and asks it what the code means: the classifications of the second pass of coloring, and the completion list. A [`NewFilePlace`] tells a
//! language what it needs to write the contents of a new file.

mod completion_commit;
mod completion_description;
mod completion_item;
mod completion_list;
mod completion_trigger;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod language_document;
mod language_service;
mod language_service_error;
mod new_file_place;
mod reference_count;
mod symbol_highlight;
mod symbol_information;

pub use completion_commit::CompletionCommit;
pub use completion_description::{CompletionDescription, DescriptionPart};
pub use completion_item::{Accessibility, CompletionInsertion, CompletionItem, CompletionItemId, CompletionItemKind};
pub use completion_list::CompletionList;
pub use completion_trigger::CompletionTrigger;
pub use language_document::{
    LanguageDocument, PendingCommit, PendingCompletion, PendingDescription, PendingHighlights, PendingInformation, PendingReferenceCount,
    SemanticClassification,
};
pub use language_service::LanguageService;
pub use language_service_error::LanguageServiceError;
pub use new_file_place::NewFilePlace;
pub use reference_count::ReferenceCount;
pub use symbol_highlight::{SymbolHighlight, SymbolHighlightKind};
pub use symbol_information::{InformationSection, InformationSectionKind, SymbolInformation};
