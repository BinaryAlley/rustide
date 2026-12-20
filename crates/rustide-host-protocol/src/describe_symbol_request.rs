//! The [`DescribeSymbolRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host what is known about the name at a position of an open document (SYMINFO-040).
///
/// The host answers with one [`crate::DescribeSymbolResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescribeSymbolRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// A place in the name or directly behind it.
    pub position: Utf16Offset,
}

#[cfg(test)]
#[path = "../tests/unit/describe_symbol_request.rs"]
mod tests;
