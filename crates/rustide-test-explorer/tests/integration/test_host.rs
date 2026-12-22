//! What a host for tests says and is asked (TESTEXP-121 to TESTEXP-129), for the tests that play one.

use rustide_host_protocol::{
    DiscoverTestsRequest, DiscoverTestsResponse, DiscoveredTest, MessageFromHost, MessageToHost, RequestId, RunTestsRequest, RunTestsResponse, TestOutcome,
    TestOutput, TestOutputNotification, TestOutputSeverity, TestRequestOutcome, TestResult, TestResultsNotification, TestRunStartedNotification,
    TestsDiscoveredNotification,
};
use rustide_test_explorer::TestItem;

use crate::test_explorer_shell::PROJECT;

/// The number of the one request that each host gets.
pub(crate) const REQUEST: RequestId = RequestId::new(1);

/// The framework that the tests of [`PROJECT`] are built for.
pub(crate) const FRAMEWORK: &str = "net11.0";

/// Returns `test` as a host names it when it finds it.
pub(crate) fn found(test: &TestItem) -> DiscoveredTest {
    let source = test.source.as_ref();
    DiscoveredTest {
        identifier: test.identifier.clone(),
        fully_qualified_name: test.fully_qualified_name.clone(),
        name: test.name.clone(),
        namespace_name: test.namespace_name.clone(),
        class_name: test.class_name.clone(),
        method_name: test.method_name.clone(),
        source_path: source.map(|(path, _)| path.to_string_lossy().into_owned()),
        source_line: source.map(|(_, line)| *line),
        traits: Vec::new(),
    }
}

/// Returns the message that names `tests` as tests of [`PROJECT`], and says whether that `is_last` for the project.
pub(crate) fn discovered(tests: &[TestItem], is_last: bool) -> MessageFromHost {
    MessageFromHost::TestsDiscoveredNotification(TestsDiscoveredNotification {
        request_id: REQUEST,
        project_path: PROJECT.to_owned(),
        target_framework: FRAMEWORK.to_owned(),
        tests: tests.iter().map(found).collect(),
        is_last,
    })
}

/// Returns the message that says that all tests were looked for.
pub(crate) fn finding_ended() -> MessageFromHost {
    MessageFromHost::DiscoverTestsResponse(DiscoverTestsResponse {
        request_id: REQUEST,
        outcome: TestRequestOutcome::Completed,
        test_project_count: 1,
        not_built_project_paths: Vec::new(),
        duration_milliseconds: 5,
    })
}

/// Returns the message that says that a run of `test_count` tests begins.
pub(crate) fn run_started(test_count: u32) -> MessageFromHost {
    MessageFromHost::TestRunStartedNotification(TestRunStartedNotification { request_id: REQUEST, test_count })
}

/// Returns the result of `test`: `outcome` after 1.5 ms, with `message`.
pub(crate) fn result_of(test: &TestItem, outcome: TestOutcome, message: Option<&str>) -> TestResult {
    TestResult {
        test_identifier: test.identifier.clone(),
        outcome,
        duration_microseconds: 1_500,
        message: message.map(str::to_owned),
        stack_trace: None,
        standard_output: None,
        is_text_cut: false,
    }
}

/// Returns the message that says that the tests `started` began, and brings `results`.
pub(crate) fn results(started: &[&TestItem], results: Vec<TestResult>) -> MessageFromHost {
    MessageFromHost::TestResultsNotification(TestResultsNotification {
        request_id: REQUEST,
        started_test_identifiers: started.iter().map(|test| test.identifier.clone()).collect(),
        results,
    })
}

/// Returns the message that brings `text` for the "Tests" output, as a text of `severity`.
pub(crate) fn output(severity: TestOutputSeverity, text: &str) -> MessageFromHost {
    MessageFromHost::TestOutputNotification(TestOutputNotification { request_id: REQUEST, outputs: vec![TestOutput { severity, text: text.to_owned() }] })
}

/// Returns the message that ends a run with `outcome`.
pub(crate) fn run_ended(outcome: TestRequestOutcome) -> MessageFromHost {
    MessageFromHost::RunTestsResponse(RunTestsResponse {
        request_id: REQUEST,
        outcome,
        missing_test_count: 0,
        not_built_project_paths: Vec::new(),
        duration_milliseconds: 40,
    })
}

/// Returns the request to find tests that `message` is, if it is one.
pub(crate) fn discover_request(message: &MessageToHost) -> Option<&DiscoverTestsRequest> {
    if let MessageToHost::DiscoverTestsRequest(request) = message { Some(request) } else { None }
}

/// Returns the request to run tests that `message` is, if it is one.
pub(crate) fn run_request(message: &MessageToHost) -> Option<&RunTestsRequest> {
    if let MessageToHost::RunTestsRequest(request) = message { Some(request) } else { None }
}

/// Returns the identifiers of the tests that `request` names for [`PROJECT`], sorted, or `None` when it asks for all tests of the solution.
pub(crate) fn asked_identifiers(request: &RunTestsRequest) -> Option<Vec<String>> {
    let projects = request.projects.as_ref()?;
    let of_project = projects.iter().filter(|project| project.project_path == PROJECT && project.target_framework.as_deref() == Some(FRAMEWORK));
    let mut identifiers: Vec<String> = of_project.flat_map(|project| project.test_identifiers.clone().unwrap_or_default()).collect();
    identifiers.sort();
    Some(identifiers)
}

/// Returns the test of `tests` that the list names `name`.
///
/// # Panics
///
/// Panics when no test has the name, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test that is not there must fail the test that names it")]
pub(crate) fn test_named<'tests>(tests: &'tests [TestItem], name: &str) -> &'tests TestItem {
    tests.iter().find(|test| test.name == name).expect("a test has this name")
}
