//! The [`CSharpClassifier`] type.

use std::sync::Arc;

use rustide_syntax::{Classification, Classifier, DocumentClassifier, SyntaxError, TreeSitterClassifier};

use crate::{csharp_keywords::keyword_patterns, csharp_syntax_extension::CSharpSyntaxExtension};

/// Rustide's own highlight query for C#.
const HIGHLIGHTS_QUERY: &str = include_str!("../queries/highlights.scm");

/// The syntax pass of C# coloring (specs/editor/syntax-coloring.md): what each piece of a C# text is, worked out from
/// the text alone, at once and incrementally. Its classifications are the shared names of
/// [`rustide_syntax::Classification`]; the kinds the spec gives to the semantic pass are left to the language host.
#[derive(Debug)]
pub struct CSharpClassifier {
    /// The tree-sitter classifier with the C# grammar and our highlight query.
    syntax: TreeSitterClassifier,
}

impl CSharpClassifier {
    /// Creates the C# classifier.
    ///
    /// # Errors
    ///
    /// Returns a [`SyntaxError`] when the C# grammar or the highlight query cannot be loaded, which only a broken build
    /// causes.
    pub fn new() -> Result<Self, SyntaxError> {
        let extension = Arc::new(CSharpSyntaxExtension);
        let query = format!("{HIGHLIGHTS_QUERY}\n{}", keyword_patterns());
        let syntax = TreeSitterClassifier::with_extension(tree_sitter_c_sharp::LANGUAGE, &query, &Classification::WELL_KNOWN, Some(extension))?;
        Ok(Self { syntax })
    }
}

impl Classifier for CSharpClassifier {
    fn start_document(&self) -> Box<dyn DocumentClassifier> {
        self.syntax.start_document()
    }
}

#[cfg(test)]
#[path = "../tests/unit/csharp_classifier.rs"]
mod tests;
