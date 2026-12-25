//! The behavior test of TESTEXP-111 through MCP: an agent that may not run programs asks for the tests of a solution to be run, is told which permission is
//! missing, and nothing has happened, against a real workbench whose hosts a program plays.

use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_user_interface::fixtures::with_mcp_on;
use rustide_workspace::fixtures::FakeTestHostProgram;
use serde_json::{Value, json};

use crate::{
    dangerous_actions_over_mcp::is_refused,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// How long the test waits for the tests to be found.
pub(crate) const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// The fully qualified name of the one test of the solution.
pub(crate) const TEST_NAME: &str = "Shop.Tests.CartTests.Adds_the_price";

/// What identifies that test for the host.
pub(crate) const TEST_IDENTIFIER: &str = "shop-tests|net10.0|1";

/// The message with which the test fails when it is run, which it must not be.
pub(crate) const FAILURE: &str = "MARKER-THE-TEST-RAN";

/// Returns the line of the message `kind` of a host with the fields `body` beside the number of the request, which is that of the request the host got.
pub(crate) fn host_line(kind: &str, body: &Value) -> String {
    let fields = body.to_string();
    let rest = fields.strip_prefix('{').unwrap_or(&fields);
    format!(r#"{{"type":"{kind}","body":{{"requestId":{},{rest}}}"#, FakeTestHostProgram::REQUEST)
}

/// Returns the lines with which a host answers a request to find the tests of the project at `project`: the one test, whose file is `source`.
pub(crate) fn discovery_lines(project: &Path, source: &Path) -> Vec<String> {
    let test = json!({
        "identifier": TEST_IDENTIFIER,
        "fullyQualifiedName": TEST_NAME,
        "name": "Adds_the_price",
        "namespaceName": "Shop.Tests",
        "className": "CartTests",
        "methodName": "Adds_the_price",
        "sourcePath": source,
        "sourceLine": 12,
        "traits": [],
    });
    let found = json!({ "projectPath": project, "targetFramework": "net10.0", "tests": [test], "isLast": true });
    let done = json!({ "outcome": "completed", "testProjectCount": 1, "notBuiltProjectPaths": [], "durationMilliseconds": 5 });
    vec![host_line("testsDiscoveredNotification", &found), host_line("discoverTestsResponse", &done)]
}

/// Returns the lines with which a host answers a request to run tests: the one test fails with [`FAILURE`].
pub(crate) fn run_lines() -> Vec<String> {
    let result = json!({
        "testIdentifier": TEST_IDENTIFIER,
        "outcome": "failed",
        "durationMicroseconds": 1_500,
        "message": FAILURE,
        "stackTrace": null,
        "standardOutput": null,
        "isTextCut": false,
    });
    let ended = json!({ "outcome": "completed", "missingTestCount": 0, "notBuiltProjectPaths": [], "durationMilliseconds": 40 });
    vec![
        host_line("testRunStartedNotification", &json!({ "testCount": 1 })),
        host_line("testResultsNotification", &json!({ "startedTestIdentifiers": [TEST_IDENTIFIER], "results": [result] })),
        host_line("runTestsResponse", &ended),
    ]
}

/// Covers TESTEXP-111 and TESTEXP-112 through MCP: an agent reads the tests that were found, and each command that runs them is refused with the missing
/// permission. No host is started for it, and the states of the tests and of the run are as before.
#[test]
fn serve_mcp_when_an_agent_runs_tests_without_run_programs_should_refuse_and_leave_everything_as_it_was() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let (solution, project) = (folder.path().join("Shop.slnx"), folder.path().join("Shop.Tests").join("Shop.Tests.csproj"));
    let source = folder.path().join("Shop.Tests").join("CartTests.cs");
    fs::create_dir_all(folder.path().join("Shop.Tests")).expect("the folder can be made");
    for (path, text) in
        [(&solution, r#"<Solution><Project Path="Shop.Tests/Shop.Tests.csproj" /></Solution>"#), (&project, "<Project />"), (&source, "// tests\n")]
    {
        fs::write(path, text).expect("the file can be written");
    }
    let host = FakeTestHostProgram::answering(&[(project.as_path(), vec![source.as_path()])], &discovery_lines(&project, &source), &run_lines())
        .expect("the program can be written");
    let context = TestAppContext::single();
    let workbench =
        context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing())).expect("the workbench is created once");
    open_solution_as_a_person(&context, &workbench, &solution).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: Value| {
        let responses = mcp_session(&context, &client, Vec::new(), &[tool_call(1, name, &arguments)]);
        context.run_until_parked();
        tool_result(responses.first())
    };
    let pass_time = || {
        thread::park_timeout(Duration::from_millis(5));
        context.executor().advance_clock(Duration::from_millis(5));
    };
    let started_hosts = || host.notes().unwrap_or_default().into_iter().filter(|note| note != "services").collect::<Vec<String>>();
    let is_readable = !call("state_test-explorer_tests", json!({})).1;
    let deadline = Instant::now() + WAIT_LIMIT;
    while is_readable && !call("state_test-explorer_tests", json!({})).0.to_string().contains(TEST_NAME) && Instant::now() < deadline {
        pass_time();
    }
    let before = (call("state_test-explorer_tests", json!({})), call("state_test-explorer_run", json!({})), started_hosts());

    // Act
    let refused = [
        call("command_test_run-all", json!({})),
        call("command_test_run", json!({})),
        call("command_test_run", json!({ "fullNames": TEST_NAME })),
        call("command_test_run-failed", json!({})),
        call("command_test_debug-all", json!({})),
    ];
    for _ in 0..200 {
        pass_time();
    }
    let after = (call("state_test-explorer_tests", json!({})), call("state_test-explorer_run", json!({})), started_hosts());

    // Assert
    assert!(is_readable, "the tests cannot be read through MCP");
    assert!(!before.0.1 && before.0.0.to_string().contains(TEST_NAME), "the tests were not found: {before:?}");
    assert!(!before.1.1, "the run cannot be read through MCP: {before:?}");
    for result in &refused {
        assert!(is_refused(Some(result), "Run Programs"), "{result:?}");
    }
    assert_eq!(after, before);
    assert!(!after.0.0.to_string().contains(FAILURE), "the test was run: {after:?}");
}
