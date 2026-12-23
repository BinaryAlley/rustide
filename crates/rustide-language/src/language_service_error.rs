//! The [`LanguageServiceError`] type.

/// Why a [`crate::LanguageDocument`] gave no answer to a request. Every kind of request ends with it, so its words name none of them: whoever shows the
/// error says what was asked for.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LanguageServiceError {
    /// The answer would be for another version of the text, or the request was cancelled; asking again for the current
    /// version may succeed.
    #[error("the answer is no longer needed or no longer matches the text")]
    Outdated,
    /// The language service is not running or stopped while answering.
    #[error("the language service is not available: {reason}")]
    Unavailable {
        /// Why.
        reason: String,
    },
    /// The language service could not answer the request.
    #[error("the language service could not answer: {message}")]
    Failed {
        /// Why, in the words of the language service, passed through unchanged.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/language_service_error.rs"]
mod tests;
