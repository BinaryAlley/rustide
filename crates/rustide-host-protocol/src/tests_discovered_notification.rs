//! The [`TestsDiscoveredNotification`] type.

use crate::RequestId;

/// Names tests of one project and target framework that the host found for a [`crate::DiscoverTestsRequest`] or a [`crate::RunTestsRequest`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestsDiscoveredNotification {
    /// The request this notification belongs to.
    pub request_id: RequestId,
    /// The absolute path of the project file.
    pub project_path: String,
    /// The target framework the tests were found for, such as `net10.0`.
    pub target_framework: String,
    /// The tests. The list may be empty.
    pub tests: Vec<DiscoveredTest>,
    /// Whether this is the last notification for this project and target framework: it has no tests but those named for it since the request began.
    pub is_last: bool,
}

/// A test that the host found.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscoveredTest {
    /// Names the test among all tests of the solution, and stays the same in later requests while its project, target framework and names stay the same. The
    /// frontend does not take it apart.
    pub identifier: String,
    /// Namespace, class and method, such as `Shop.Tests.CartTests.Adds_the_price`. The cases of one method share it.
    pub fully_qualified_name: String,
    /// What the list shows: the method's name, for a case with its arguments, or the name its author gave it.
    pub name: String,
    /// The namespace of its class, or `None` when it has none or it is not known.
    pub namespace_name: Option<String>,
    /// The name of its class without the namespace.
    pub class_name: Option<String>,
    /// The name of its method.
    pub method_name: Option<String>,
    /// The absolute path of the file with its method, or `None` when it is not known.
    pub source_path: Option<String>,
    /// The line of its method in that file, the first line being 1; `None` exactly when `source_path` is.
    pub source_line: Option<u32>,
    /// Its traits, in the order the test platform reports them.
    pub traits: Vec<TestTrait>,
}

/// A trait of a test: a name with a value, such as `Category` with `Fast`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestTrait {
    /// The name of the trait.
    pub name: String,
    /// Its value, which may be empty.
    pub value: String,
}

#[cfg(test)]
#[path = "../tests/unit/tests_discovered_notification.rs"]
mod tests;
