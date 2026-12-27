//! The [`QuickActionChangesRequest`] type.

use crate::{FixAllScope, QuickActionListId, QuickActionNumber, RequestId, written_option::deserialize_written_option};

/// Asks the host what a quick action changes, for its preview and for applying it (QUICKACT-025).
///
/// It answers with one [`crate::QuickActionChangesResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuickActionChangesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document that the list is for.
    pub path: String,
    /// The version of the document's text that the list is for.
    pub version: u64,
    /// The list that the action is in.
    pub list: QuickActionListId,
    /// The number of the action.
    pub action: QuickActionNumber,
    /// Where everything that is the same is fixed, one of the action's scopes, or `None` for the one place. A message writes that as `null`.
    #[serde(deserialize_with = "deserialize_written_option")]
    pub fix_all: Option<FixAllScope>,
}
