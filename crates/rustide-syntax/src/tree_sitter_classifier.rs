//! The [`TreeSitterClassifier`] type.

use std::{fmt, sync::Arc};

use tree_sitter::{Language, Parser, Query};
use tree_sitter_language::LanguageFn;

use crate::{Classification, Classifier, DocumentClassifier, SyntaxError, SyntaxExtension, tree_sitter_document_classifier::TreeSitterDocumentClassifier};

/// A [`Classifier`] for any language with a tree-sitter grammar: it parses the text with the grammar, incrementally
/// after each edit, and classifies the nodes a highlight query captures. Where the text does not parse, a text of up to
/// 256 KiB is parsed again from scratch, so its colors do not depend on the edits that led to it; a larger one keeps
/// the incremental parse, whose recovery from the error may differ.
///
/// Each capture in the query is named after the classification it gives, with a leading `@` (`@keyword.control`). A
/// capture whose name starts with `_` (`@_modifier`) classifies nothing: it only names a node for a predicate.
/// Where captures overlap, the innermost one wins (an escape inside a string); where one node is captured by several
/// patterns, the pattern that comes first in the query wins. Text no capture covers has no classification.
///
/// Besides tree-sitter's own predicates, a pattern may use:
///
/// - `(#has-ancestor? @capture kind ...)`, which holds when one of the captured node's ancestors is of one of the kinds;
/// - `(#set! extends-to-end)`, which makes the pattern's capture classify everything from its start to the end of the text, over every other capture, as an
///   unclosed block comment does. While such a capture exists, each update runs to the end of the text, and so does the first update after it goes away.
///
/// With a [`SyntaxExtension`], the classifier parses only the ranges the extension's `preprocess` leaves to the
/// grammar and adds the extension's own spans as they are. Each span the query gives is passed to `refine`, whose
/// spans replace it. Words that the parser skipped while recovering from a syntax error, inside an `ERROR` node and
/// not part of any of its children, are passed to `classify_skipped_word`, and classified as it says where no capture
/// of the query covers them.
pub struct TreeSitterClassifier {
    /// The grammar, the query and the classification of each of the query's captures, shared with every document.
    grammar: Arc<ClassifierGrammar>,
}

impl TreeSitterClassifier {
    /// Creates a classifier for the grammar `language` with the highlight query `highlights_query`, whose captures
    /// are each named after one of `classifications`.
    ///
    /// # Errors
    ///
    /// Returns [`SyntaxError::IncompatibleGrammar`] when the grammar does not suit this build's tree-sitter library,
    /// [`SyntaxError::InvalidQuery`] when the query does not parse against the grammar, and
    /// [`SyntaxError::UnknownCapture`] when it captures a name that is not one of `classifications`.
    pub fn new(language: LanguageFn, highlights_query: &str, classifications: &[Classification]) -> Result<Self, SyntaxError> {
        Self::with_extension(language, highlights_query, classifications, None)
    }

    /// Creates a classifier as [`TreeSitterClassifier::new`] does, with `extension`, when given, adding what the
    /// grammar and the query cannot express.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`TreeSitterClassifier::new`].
    pub fn with_extension(
        language: LanguageFn,
        highlights_query: &str,
        classifications: &[Classification],
        extension: Option<Arc<dyn SyntaxExtension>>,
    ) -> Result<Self, SyntaxError> {
        let language = Language::new(language);
        Parser::new().set_language(&language).map_err(|error| SyntaxError::IncompatibleGrammar { message: error.to_string() })?;
        let query = Query::new(&language, highlights_query).map_err(|error| SyntaxError::InvalidQuery { message: error.to_string() })?;
        let capture_classifications = query
            .capture_names()
            .iter()
            .map(|name| {
                if name.starts_with('_') {
                    return Ok(None);
                }
                classifications
                    .iter()
                    .copied()
                    .find(|classification| classification.name() == *name)
                    .map(Some)
                    .ok_or_else(|| SyntaxError::UnknownCapture { name: (*name).to_owned() })
            })
            .collect::<Result<Vec<Option<Classification>>, SyntaxError>>()?;
        let error_query = Query::new(&language, "(ERROR) @error").map_err(|error| SyntaxError::IncompatibleGrammar { message: error.to_string() })?;
        Ok(Self { grammar: Arc::new(ClassifierGrammar { language, query, capture_classifications, extension, error_query }) })
    }
}

impl fmt::Debug for TreeSitterClassifier {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TreeSitterClassifier").field("captures", &self.grammar.capture_classifications).finish_non_exhaustive()
    }
}

impl Classifier for TreeSitterClassifier {
    fn start_document(&self) -> Box<dyn DocumentClassifier> {
        Box::new(TreeSitterDocumentClassifier::new(Arc::clone(&self.grammar)))
    }
}

/// What every document of a tree-sitter language shares.
pub(crate) struct ClassifierGrammar {
    /// The grammar.
    pub(crate) language: Language,
    /// The highlight query.
    pub(crate) query: Query,
    /// The classification each of the query's captures gives, by capture index; `None` for a helper capture.
    pub(crate) capture_classifications: Vec<Option<Classification>>,
    /// What the language adds to the grammar and the query, if anything.
    pub(crate) extension: Option<Arc<dyn SyntaxExtension>>,
    /// Finds the nodes where the parser recovered from a syntax error, whose skipped words the extension classifies.
    pub(crate) error_query: Query,
}

impl fmt::Debug for ClassifierGrammar {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ClassifierGrammar").field("capture_classifications", &self.capture_classifications).finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/tree_sitter_classifier.rs"]
mod tests;
