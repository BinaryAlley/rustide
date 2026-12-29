//! The [`ReadPackageTextResponse`] type.

use crate::{PackageFailure, RequestId};

/// Ends a [`crate::ReadPackageTextRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadPackageTextResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ReadPackageTextOutcome,
}

/// How a [`crate::ReadPackageTextRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ReadPackageTextOutcome {
    /// The text is there.
    Read {
        /// The text as the author wrote it, at most [`crate::PackageMessageLimits::PACKAGE_TEXT_LENGTH`] characters. It can hold anything.
        text: String,
        /// Whether the end is missing, because the text was longer.
        is_cut: bool,
    },
    /// The package has no such text, or it is no text, or nobody has the package.
    Missing,
    /// The frontend cancelled the request.
    Cancelled,
    /// The text could not be read.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

#[cfg(test)]
#[path = "../tests/unit/read_package_text_response.rs"]
mod tests;
