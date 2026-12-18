//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod fake_language_document;
mod fake_language_service;

pub use fake_language_document::FakeLanguageDocument;
pub use fake_language_service::FakeLanguageService;
