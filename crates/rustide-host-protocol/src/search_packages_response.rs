//! The [`SearchPackagesResponse`] type.

use crate::{PackageFailure, PackageOwner, RequestId};

/// Ends a [`crate::SearchPackagesRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchPackagesResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: SearchPackagesOutcome,
}

/// How a [`crate::SearchPackagesRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum SearchPackagesOutcome {
    /// The source answered.
    Found {
        /// The packages in the order of the source, at most as many as were asked for. None when nothing was found.
        packages: Vec<FoundPackage>,
        /// Whether the source may have more behind these.
        may_have_more: bool,
    },
    /// The frontend cancelled the request.
    Cancelled,
    /// The source could not be searched.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

/// A package that a search found, with what its row shows (NUGET-010, NUGET-011).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FoundPackage {
    /// The name.
    pub name: String,
    /// The latest version that counts for the search.
    pub version: String,
    /// The beginning of the author's description.
    pub description: Option<String>,
    /// The authors, as the package names them. Anybody can write anything there.
    pub authors: Option<String>,
    /// Who the package belongs to at the source, at most [`crate::PackageMessageLimits::OWNER_COUNT`]. None when the source does not say.
    pub owners: Vec<PackageOwner>,
    /// How often all versions together were downloaded, or `None` when the source does not say.
    pub download_count: Option<u64>,
    /// Whether the source has reserved the name for its owner.
    pub is_name_reserved: bool,
}

#[cfg(test)]
#[path = "../tests/unit/search_packages_response.rs"]
mod tests;
