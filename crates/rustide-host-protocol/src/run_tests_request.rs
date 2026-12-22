//! The [`RunTestsRequest`] type.

use crate::RequestId;

/// Asks a host that was started for tests (`Rustide.Host.dll test`) to find the tests of the chosen projects again and then to run the chosen ones, without
/// building. Such a host takes one request and is ended by closing its input.
///
/// The host answers with a [`crate::TestOutputNotification`] at any time; first with a [`crate::TestsDiscoveredNotification`] for each of the chosen
/// projects; then with one [`crate::TestRunStartedNotification`]; then with a [`crate::TestResultsNotification`] for each batch of results; and last with one
/// [`crate::RunTestsResponse`]. An identifier that names no test any more is no error: the response counts it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunTestsRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the solution file. The .NET SDK is chosen from its folder, as for a build.
    pub solution_path: String,
    /// The solution configuration whose built files are used, or `None` for the solution's default.
    pub configuration: Option<String>,
    /// The solution platform, or `None` for the solution's default.
    pub platform: Option<String>,
    /// What to run, or `None` for all tests of every test project of the solution.
    pub projects: Option<Vec<TestProjectSelection>>,
}

/// The tests of one project that a [`RunTestsRequest`] runs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestProjectSelection {
    /// The absolute path of the project file.
    pub project_path: String,
    /// The target framework to run, such as `net10.0`, or `None` for each one the project has.
    pub target_framework: Option<String>,
    /// The identifiers ([`crate::DiscoveredTest::identifier`]) of the tests to run, or `None` for all tests of the project.
    pub test_identifiers: Option<Vec<String>>,
}

#[cfg(test)]
#[path = "../tests/unit/run_tests_request.rs"]
mod tests;
