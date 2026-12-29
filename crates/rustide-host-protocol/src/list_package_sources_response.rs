//! The [`ListPackageSourcesResponse`] type.

use crate::{PackageFailure, RequestId};

/// Ends a [`crate::ListPackageSourcesRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListPackageSourcesResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ListPackageSourcesOutcome,
}

/// How a [`crate::ListPackageSourcesRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ListPackageSourcesOutcome {
    /// The sources are known.
    Listed {
        /// The sources in the order of the configuration files, at most [`crate::PackageMessageLimits::SOURCE_COUNT`].
        sources: Vec<PackageSource>,
    },
    /// The frontend cancelled the request.
    Cancelled,
    /// The sources could not be listed.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

/// A place that packages come from. Nothing in it tells an account, a password or a key (NUGET-061).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageSource {
    /// The name, which identifies the source in the other requests. Two names that differ only in the case of their letters are the same.
    pub name: String,
    /// Where it is.
    pub place: PackageSourcePlace,
    /// Whether it is switched on. Only then can it be asked.
    pub is_enabled: bool,
}

/// Where a [`PackageSource`] is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PackageSourcePlace {
    /// On a server.
    Server {
        /// The scheme, the host and the port if it is an unusual one, such as `https://api.nuget.org`. The rest of the address may hold a key and is not told.
        address: String,
    },
    /// In a folder, on this computer or a shared one.
    Folder {
        /// The absolute path of the folder, which need not exist.
        path: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/list_package_sources_response.rs"]
mod tests;
