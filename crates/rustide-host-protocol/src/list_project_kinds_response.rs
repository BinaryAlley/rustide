//! The [`ListProjectKindsResponse`] type.

use crate::{OfferedProjectKind, RequestId};

/// Ends a [`crate::ListProjectKindsRequest`] (NEWPROJ-082): nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListProjectKindsResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ListProjectKindsOutcome,
}

/// How a [`crate::ListProjectKindsRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ListProjectKindsOutcome {
    /// The kinds are known.
    Listed {
        /// The version of the .NET SDK that offers them, such as `11.0.101`.
        sdk_version: String,
        /// The kinds, at most [`crate::ProjectMessageLimits::KIND_COUNT`].
        kinds: Vec<OfferedProjectKind>,
        /// How many kinds are missing, because they are past a limit or cannot be read.
        left_out_kind_count: u32,
    },
    /// There is no .NET SDK for the folder.
    NoSdk {
        /// The version that a `global.json` asks for, or `None` when none asks for one.
        requested_version: Option<String>,
        /// The absolute path of that `global.json`; `None` exactly when `requested_version` is.
        global_json_path: Option<String>,
    },
    /// The `global.json` that counts for the folder names places of SDKs, and none that lies there is run (NEWPROJ-114).
    SdkBroughtAlong {
        /// The absolute path of that `global.json`.
        global_json_path: String,
    },
    /// The frontend cancelled the request.
    Cancelled,
    /// The kinds could not be listed.
    Failed {
        /// Why, in the words of the SDK.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/list_project_kinds_response.rs"]
mod tests;
