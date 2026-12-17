//! The [`SyntaxError`] type.

/// Why a classifier could not be built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SyntaxError {
    /// The grammar cannot be used by the tree-sitter library this build has.
    #[error("the grammar cannot be loaded: {message}")]
    IncompatibleGrammar {
        /// What the tree-sitter library reported.
        message: String,
    },
    /// The highlight query does not parse, or names something the grammar does not have.
    #[error("the highlight query is not valid: {message}")]
    InvalidQuery {
        /// What the tree-sitter library reported.
        message: String,
    },
    /// The highlight query captures a name that is not one of the classifications it was given.
    #[error("the highlight query captures `{name}`, which is not one of the given classifications")]
    UnknownCapture {
        /// The capture's name.
        name: String,
    },
}
