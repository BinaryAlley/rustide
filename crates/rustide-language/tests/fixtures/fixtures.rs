//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod completion_item;
mod fake_language_document;
mod fake_language_document_without_completion;
mod fake_language_service;
mod fake_reference_search;
mod inheritance_margin_item;

pub use completion_item::{CompletionItemFixture, CompletionItemOverrides};
pub use fake_language_document::FakeLanguageDocument;
pub use fake_language_document_without_completion::FakeLanguageDocumentWithoutCompletion;
pub use fake_language_service::{FakeInputCompletion, FakeLanguageService};
pub use fake_reference_search::FakeReferenceSearch;
pub use inheritance_margin_item::{
    InheritanceMarginItemFixture, InheritanceMarginItemOverrides, InheritancePlaceFixture, InheritancePlaceOverrides, InheritanceTargetFixture,
    InheritanceTargetOverrides,
};
