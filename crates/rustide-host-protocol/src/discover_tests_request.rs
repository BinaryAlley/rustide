//! The [`DiscoverTestsRequest`] type.

use crate::RequestId;

/// Asks a host that was started for tests (`Rustide.Host.dll test`) for the tests of test projects, without building and without running a test. Such a host
/// takes one request and is ended by closing its input; a host that was started in another way does not answer.
///
/// The host answers with a [`crate::TestOutputNotification`] for what finding the tests says and a [`crate::TestsDiscoveredNotification`] for the tests it
/// finds, in the order things happened, and last with one [`crate::DiscoverTestsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscoverTestsRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the solution file. The .NET SDK is chosen from its folder, as for a build.
    pub solution_path: String,
    /// The solution configuration whose built files are used, or `None` for the solution's default.
    pub configuration: Option<String>,
    /// The solution platform, or `None` for the solution's default.
    pub platform: Option<String>,
    /// The absolute paths of the project files to look in, or `None` for every test project of the solution.
    pub project_paths: Option<Vec<String>>,
}

#[cfg(test)]
#[path = "../tests/unit/discover_tests_request.rs"]
mod tests;
