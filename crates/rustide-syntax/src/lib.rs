//! What each piece of a text is, for coloring: the classification names, the extension point of the syntax pass of coloring, and
//! incremental tree-sitter classification; and the syntax tree of a text, for what a language reads in it besides colors.

mod classification;
mod classification_update;
mod classified_span;
mod classifier;
mod document_classifier;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod syntax_extension;
mod syntax_tree;
mod tree_sitter_classifier;
mod tree_sitter_document_classifier;

pub use classification::Classification;
pub use classification_update::ClassificationUpdate;
pub use classified_span::ClassifiedSpan;
pub use classifier::Classifier;
pub use document_classifier::DocumentClassifier;
pub use error::SyntaxError;
pub use syntax_extension::{Preprocessed, SyntaxExtension};
pub use syntax_tree::parse_text;
pub use tree_sitter::{Node, Tree};
pub use tree_sitter_classifier::TreeSitterClassifier;
pub use tree_sitter_language::LanguageFn;
