//! The [`ReadExpressionRequest`] type.

use crate::{RequestId, written_option::deserialize_written_option};

/// Asks the host what an expression means at the statement where a program is paused, before the debugger evaluates it (EXPREAD-010).
///
/// It answers with one [`crate::ReadExpressionResponse`]. The expression is read as if it stood directly before the statement.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadExpressionRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the source file that the frame is in.
    pub path: String,
    /// The version of the document's text the place refers to, or `None` when the file is not open. A message writes that as `null`.
    #[serde(deserialize_with = "deserialize_written_option")]
    pub version: Option<u64>,
    /// The line of the current statement, counted from 0.
    pub line: u32,
    /// Where the statement starts in its line, in UTF-16 code units, counted from 0.
    pub column: u32,
    /// The expression as the user typed it, of at most 4,096 UTF-16 code units. The host answers a longer one with [`crate::ReadExpressionOutcome::Failed`].
    pub expression: String,
    /// What the user typed as the new value of the expression, of the same length at most, or `None` when nothing is to be set. A message writes that as
    /// `null`.
    #[serde(deserialize_with = "deserialize_written_option")]
    pub value: Option<String>,
}
