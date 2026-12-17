//! The [`SyntaxExtension`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, TextSnapshot};

use crate::{Classification, ClassifiedSpan};

/// What a language adds to a [`crate::TreeSitterClassifier`] that its grammar and highlight query cannot express: text
/// the grammar must not see, such as preprocessor directives and the code they leave out, and finer spans inside the
/// ones the query gives, such as the markup inside documentation comments or a link inside a string.
pub trait SyntaxExtension: Send + Sync {
    /// Splits `snapshot` into the ranges the grammar parses and the spans this extension classifies itself instead. The
    /// classifier parses only `parsed`, as if the rest were not there, and takes `spans` as they are.
    fn preprocess(&self, snapshot: &TextSnapshot) -> Preprocessed;

    /// Adds to `refined` the spans that replace `span`, a span the query gave, whose text is `text`. The added spans
    /// are in order, inside `span` and counted from the start of the document, like `span`.
    fn refine(&self, span: &ClassifiedSpan, text: &str, refined: &mut Vec<ClassifiedSpan>);

    /// Returns the classification of `word`, a word the parser skipped while recovering from a syntax error (such as
    /// the first word after an unclosed string), or `None` to leave it unclassified.
    fn classify_skipped_word(&self, word: &str) -> Option<Classification>;
}

/// How a [`SyntaxExtension`] splits a text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Preprocessed {
    /// The ranges the grammar parses, in order and not overlapping; empty when it parses the whole text.
    pub parsed: Vec<Range<ByteOffset>>,
    /// The spans the extension classifies itself, in order and not overlapping, outside `parsed`.
    pub spans: Vec<ClassifiedSpan>,
    /// What decides how the text was split, apart from where: when it is the same for two versions of a text, the
    /// split moved with the edits between them, so the earlier syntax tree can be reused.
    pub shape: Vec<String>,
}
