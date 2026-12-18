//! The [`SemanticError`] type.

/// Why a [`crate::SemanticDocument`] gave no classification.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SemanticError {
    /// The answer would be for another version of the text, or the request was cancelled; asking again for the current
    /// version may succeed.
    #[error("the classification is no longer needed or no longer matches the text")]
    Outdated,
    /// The language service is not running or stopped while answering.
    #[error("the language service is not available: {reason}")]
    Unavailable {
        /// Why.
        reason: String,
    },
    /// The language service could not classify the range.
    #[error("the language service could not classify the text: {message}")]
    Failed {
        /// Why, in the words of the language service, passed through unchanged.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/semantic_error.rs"]
mod tests;
