//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod completion_item;
mod fake_language_document;
mod fake_language_document_without_completion;
mod fake_language_service;

pub use completion_item::{CompletionItemFixture, CompletionItemOverrides};
pub use fake_language_document::FakeLanguageDocument;
pub use fake_language_document_without_completion::FakeLanguageDocumentWithoutCompletion;
pub use fake_language_service::FakeLanguageService;
