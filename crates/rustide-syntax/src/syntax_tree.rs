//! The [`parse_text`] function.

use rustide_text::TextSnapshot;
use tree_sitter::{Parser, Tree};
use tree_sitter_language::LanguageFn;

use crate::{
    SyntaxExtension,
    tree_sitter_document_classifier::{included_ranges, parse_with},
};

/// Returns the syntax tree of `snapshot` in the grammar `language`, without the text that `extension` keeps from it, such as the code that preprocessor
/// directives leave out; or `None` when it cannot be parsed. It parses the whole text, so it runs on a background thread.
pub fn parse_text(language: LanguageFn, extension: &dyn SyntaxExtension, snapshot: &TextSnapshot) -> Option<Tree> {
    let mut parser = Parser::new();
    if let Err(error) = parser.set_language(&language.into()) {
        tracing::warn!(%error, "a syntax tree grammar could not be loaded");
        return None;
    }
    if let Err(error) = parser.set_included_ranges(&included_ranges(snapshot, &extension.preprocess(snapshot).parsed)) {
        tracing::warn!(?error, "a language's preprocessing gave ranges the parser refused");
    }
    parse_with(&mut parser, snapshot, None)
}

#[cfg(test)]
#[path = "../tests/unit/syntax_tree.rs"]
mod tests;
