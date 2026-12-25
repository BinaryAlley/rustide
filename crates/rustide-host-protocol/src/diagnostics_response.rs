//! The [`DiagnosticsResponse`] type.

use serde::{Deserialize as _, Deserializer};

use crate::{RequestId, Utf16Offset};

/// Answers a [`crate::DiagnosticsRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticsResponse {
    /// The request this response answers.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: DiagnosticsOutcome,
}

/// How a [`crate::DiagnosticsRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum DiagnosticsOutcome {
    /// The document was analyzed.
    Completed {
        /// What was found, in the order of the text; of two that start at the same place the longer is first, then the worse, then the one whose id comes
        /// first. A host sends at most 1,000 (DIAG-042).
        diagnostics: Vec<CodeDiagnostic>,
        /// How many more were found that are left out.
        omitted_count: u32,
        /// Whether only the syntax was looked at, because it is not known what the document may refer to (DIAG-007).
        is_syntax_only: bool,
    },
    /// The request was cancelled, or the host does not have the document at the version it asked about.
    Cancelled,
    /// The document could not be analyzed.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

/// Something that the compiler found in a document.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeDiagnostic {
    /// Where its place starts.
    pub start: Utf16Offset,
    /// The length of its place in UTF-16 code units, which may be 0.
    pub length: u32,
    /// Its id, such as `CS0103`.
    pub id: String,
    /// How bad it is.
    pub severity: CodeDiagnosticSeverity,
    /// What is wrong, in the words of the compiler.
    pub message: String,
    /// The address of its help, or `None` when it has none.
    ///
    /// A message writes that as `null`; a diagnostic that leaves the field out is refused.
    #[serde(deserialize_with = "deserialize_written_address")]
    pub help_address: Option<String>,
}

/// How bad a [`CodeDiagnostic`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CodeDiagnosticSeverity {
    /// The project cannot be built with it.
    Error,
    /// It is probably a mistake.
    Warning,
    /// It is worth knowing.
    Message,
}

/// Reads the address of a [`CodeDiagnostic`] from `source`.
///
/// serde reads a left-out optional field as `None`. Reading the field through this function makes leaving it out an error (DIAG-041).
fn deserialize_written_address<'input, Source: Deserializer<'input>>(source: Source) -> Result<Option<String>, Source::Error> {
    Option::deserialize(source)
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics_response.rs"]
mod tests;
