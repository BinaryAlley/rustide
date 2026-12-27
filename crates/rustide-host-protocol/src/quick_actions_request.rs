//! The [`QuickActionsRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host which quick actions there are at a place of an open document (QUICKACT-022).
///
/// It answers with one [`crate::QuickActionsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuickActionsRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text that the place is in.
    pub version: u64,
    /// Where the selection starts, or the place of the caret or the pointer.
    pub start: Utf16Offset,
    /// Where the selection ends, or the same place again. Fixes are offered for the line that this is on.
    pub end: Utf16Offset,
}
