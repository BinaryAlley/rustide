//! The [`FindCallersResponse`] type.

use serde::{Deserialize as _, Deserializer};

use crate::RequestId;

/// Answers a [`crate::FindCallersRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindCallersResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: FindCallersOutcome,
}

/// How a [`crate::FindCallersRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum FindCallersOutcome {
    /// The methods were looked for.
    Completed {
        /// The methods, each once for a project; none where no member is declared at the position.
        callers: Vec<CallingMethod>,
    },
    /// The request was cancelled, or the host no longer has the version it asked about.
    #[serde(deserialize_with = "deserialize_no_fields")]
    Cancelled,
    /// The methods could not be looked for.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// A method that uses a member in its own body.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CallingMethod {
    /// The absolute path of the project file the method belongs to.
    pub project_path: String,
    /// The full name of the type it is in, with dots and without type parameters.
    pub type_name: String,
    /// Its name, without type parameters.
    pub method_name: String,
}

/// Reads an outcome that has no fields beside its kind. By itself serde would take fields there that the protocol does not define.
///
/// # Errors
///
/// Returns the error of `deserializer` when there is a field.
fn deserialize_no_fields<'de, D: Deserializer<'de>>(deserializer: D) -> Result<(), D::Error> {
    /// What has no fields.
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    #[expect(clippy::empty_structs_with_brackets, reason = "without the brackets serde would not read an object")]
    struct NoFields {}

    NoFields::deserialize(deserializer).map(|NoFields {}| ())
}

#[cfg(test)]
#[path = "../tests/unit/find_callers_response.rs"]
mod tests;
