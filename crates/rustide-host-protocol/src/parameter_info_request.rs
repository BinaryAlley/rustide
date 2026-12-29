//! The [`ParameterInfoRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host what the innermost call around a position of an open document expects (PARAMINFO-014).
///
/// The host answers with one [`crate::ParameterInfoResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParameterInfoRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// The caret's position.
    pub position: Utf16Offset,
    /// The character that was typed just before the position, or `None` when nothing was typed. One that is in a text or a comment asks for nothing.
    pub typed_character: Option<char>,
}

#[cfg(test)]
#[path = "../tests/unit/parameter_info_request.rs"]
mod tests;
