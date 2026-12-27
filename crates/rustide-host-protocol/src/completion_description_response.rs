//! The [`CompletionDescriptionResponse`] type.

use crate::{RequestId, written_option::deserialize_written_option};

/// Answers a [`crate::CompletionDescriptionRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionDescriptionResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: CompletionDescriptionOutcome,
}

/// How a [`crate::CompletionDescriptionRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum CompletionDescriptionOutcome {
    /// The description.
    Described {
        /// The text, in order; a part's text may hold line breaks.
        parts: Vec<DescriptionPart>,
    },
    /// The request was cancelled, or the entry is no longer in the document's latest list.
    Cancelled,
    /// The description could not be made.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// A piece of a description.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescriptionPart {
    /// The text.
    pub text: String,
    /// The shared classification name it is colored with as code (ADR 0003), or `None` for plain text.
    ///
    /// A message writes plain text as `null`; a part that leaves the field out is refused.
    #[serde(deserialize_with = "deserialize_written_option")]
    pub classification: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/completion_description_response.rs"]
mod tests;
