//! The extension points of a language's services that understand the code: a language contributes a
//! [`LanguageService`], the editor opens a [`LanguageDocument`] for each document of the language, keeps it told of
//! every version, and asks it what the code means, such as the classifications of the second pass of coloring.

#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod language_document;
mod language_service;
mod language_service_error;

pub use language_document::{LanguageDocument, SemanticClassification};
pub use language_service::LanguageService;
pub use language_service_error::LanguageServiceError;
