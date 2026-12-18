//! What each piece of a text is, for coloring: the classification names, the extension points of the two passes of
//! coloring (by syntax and by meaning), and incremental tree-sitter classification.

mod classification;
mod classification_update;
mod classified_span;
mod classifier;
mod document_classifier;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod semantic_classifier;
mod semantic_document;
mod semantic_error;
mod syntax_extension;
mod tree_sitter_classifier;
mod tree_sitter_document_classifier;

pub use classification::Classification;
pub use classification_update::ClassificationUpdate;
pub use classified_span::ClassifiedSpan;
pub use classifier::Classifier;
pub use document_classifier::DocumentClassifier;
pub use error::SyntaxError;
pub use semantic_classifier::SemanticClassifier;
pub use semantic_document::{SemanticClassification, SemanticDocument};
pub use semantic_error::SemanticError;
pub use syntax_extension::{Preprocessed, SyntaxExtension};
pub use tree_sitter_classifier::TreeSitterClassifier;
pub use tree_sitter_language::LanguageFn;
