//! The [`ListPackageSourcesRequest`] type.

use crate::RequestId;

/// Asks a host that was started for packages (`Rustide.Host.dll packages`) where packages come from (NUGET-063 in specs/packages/nuget-window.md). Such a host
/// takes many requests and is ended by closing its input (NUGET-046); a host that was started in another way does not answer.
///
/// The host answers with one [`crate::ListPackageSourcesResponse`]. It asks no source.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListPackageSourcesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the folder whose NuGet configuration files count, with those of the folders above it, of the user and of the computer. It also
    /// chooses the .NET SDK. The first request of a host decides about the SDK, so a host serves one solution.
    pub folder: String,
}

#[cfg(test)]
#[path = "../tests/unit/list_package_sources_request.rs"]
mod tests;
