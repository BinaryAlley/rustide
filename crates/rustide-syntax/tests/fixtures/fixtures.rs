//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod fake_classifier;
mod fake_document_classifier;
mod fake_semantic_classifier;
mod fake_semantic_document;
mod fake_syntax_extension;

pub use fake_classifier::FakeClassifier;
pub use fake_document_classifier::FakeDocumentClassifier;
pub use fake_semantic_classifier::FakeSemanticClassifier;
pub use fake_semantic_document::FakeSemanticDocument;
pub use fake_syntax_extension::FakeSyntaxExtension;
