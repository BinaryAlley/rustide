//! The behavior tests of TESTEXP-031 and TESTEXP-052 through MCP (AGENTS.md rule 62): an agent asks for the tests at the caret to be run, and goes to an
//! entry of the stack trace of a failed test, against a real workbench whose hosts a program plays.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, fixtures::with_mcp_on};
use rustide_workspace::fixtures::FakeTestHostProgram;
use serde_json::{Value, json};

use crate::{
    dangerous_actions_over_mcp::is_refused,
    tests_over_mcp::{FAILURE, TEST_IDENTIFIER, TEST_NAME, WAIT_LIMIT, discovery_lines, host_line, run_lines},
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// A line of a file that only has to have lines.
const LINE: &str = "// a line of the file\n";

/// The line of the file of the test that the stack trace names, counted from 1.
const LINE_INSIDE: usize = 12;

/// The line of the file outside the solution's folder that the stack trace names, counted from 1.
const LINE_OUTSIDE: usize = 3;

/// The text of the file of the test, with the test in it.
const CART_TESTS: &str = "\
namespace Shop.Tests;

public class CartTests
{
    [Fact]
    public void Adds_the_price()
    {
        Assert.Equal(3, 1 + 2);
    }
}
";

/// The workbench with the solution `Shop` open, whose one test a program finds and runs, and automation that answers an agent.
pub(crate) struct TestsSession {
    /// The application.
    pub(crate) context: TestAppContext,
    /// What an MCP session talks to.
    client: ChannelAutomationClient,
    /// The program that plays every host.
    host: FakeTestHostProgram,
    /// The workbench, which is kept alive.
    _workbench: Workbench,
    /// The solution's folder; removed when the session is dropped.
    folder: tempfile::TempDir,
    /// A folder outside the solution's, with a file that the project holds; removed when the session is dropped.
    outside: tempfile::TempDir,
}

impl TestsSession {
    /// Opens the solution `Shop` as a person does, with its one test, whose file holds `source_text`, and waits until the test is found. The test hosts
    /// answer a request to run tests with the lines that `run` gives for the file of the test and for a file outside the solution's folder, which the
    /// project holds too.
    ///
    /// # Errors
    ///
    /// Returns why the files, the program or the workbench could not be made, the solution did not open or the test was not found.
    pub(crate) fn open(source_text: &str, run: impl FnOnce(&Path, &Path) -> Vec<String>) -> Result<Self, Box<dyn Error>> {
        let (folder, outside) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let (solution, project) = (folder.path().join("Shop.slnx"), folder.path().join("Shop.Tests").join("Shop.Tests.csproj"));
        let (source, linked) = (folder.path().join("Shop.Tests").join("CartTests.cs"), outside.path().join("Linked.cs"));
        fs::create_dir_all(folder.path().join("Shop.Tests"))?;
        let linked_text = LINE.repeat(20);
        for (path, text) in [
            (&solution, r#"<Solution><Project Path="Shop.Tests/Shop.Tests.csproj" /></Solution>"#),
            (&project, "<Project />"),
            (&source, source_text),
            (&linked, linked_text.as_str()),
        ] {
            fs::write(path, text)?;
        }
        let project_files = vec![source.as_path(), linked.as_path()];
        let host = FakeTestHostProgram::answering(&[(project.as_path(), project_files)], &discovery_lines(&project, &source), &run(&source, &linked))?;
        let context = TestAppContext::single();
        let workbench = context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing()))?;
        open_solution_as_a_person(&context, &workbench, &solution).map_err(|outcome| format!("the solution did not open: {outcome:?}"))?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let session = Self { context, client, host, _workbench: workbench, folder, outside };
        if !session.wait_until(|waiting| waiting.call("state_test-explorer_tests", &json!({})).0.to_string().contains(TEST_NAME)) {
            return Err("the test was not found".into());
        }
        Ok(session)
    }

    /// Returns the file of the test, which is in the solution's folder.
    pub(crate) fn source(&self) -> PathBuf {
        self.folder.path().join("Shop.Tests").join("CartTests.cs")
    }

    /// Returns the file that the project holds outside the solution's folder.
    fn linked(&self) -> PathBuf {
        self.outside.path().join("Linked.cs")
    }

    /// Calls the tool `name` with `arguments` in an MCP session of its own, which was given no folder, and returns its result and whether it is an error.
    pub(crate) fn call(&self, name: &str, arguments: &Value) -> (Value, bool) {
        let responses = mcp_session(&self.context, &self.client, Vec::new(), &[tool_call(1, name, arguments)]);
        self.context.run_until_parked();
        tool_result(responses.first())
    }

    /// Runs the command `id` as a person does.
    pub(crate) fn run_as_a_person(&self, id: &'static str) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app));
        self.context.run_until_parked();
        outcome
    }

    /// Lets a moment pass for the application and for its threads.
    fn pass_time(&self) {
        thread::park_timeout(Duration::from_millis(5));
        self.context.executor().advance_clock(Duration::from_millis(5));
    }

    /// Lets time pass until `is_met` holds, and returns whether that happened in time.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            if is_met(self) {
                return true;
            }
            self.pass_time();
        }
        false
    }

    /// Returns what the hosts noted so far, without the hosts of the language services.
    pub(crate) fn started_hosts(&self) -> Vec<String> {
        self.host.notes().unwrap_or_default().into_iter().filter(|note| note != "services").collect()
    }

    /// Returns whether the result of the test shows [`FAILURE`], with which it fails when it is run.
    fn has_failed(&self) -> bool {
        self.call("state_test-explorer_tests", &json!({})).0.to_string().contains(FAILURE)
    }
}

/// Returns the lines with which a host answers a request to run tests: the one test fails with [`FAILURE`] and a stack trace of three entries, one inside
/// a test framework, one in `source` and one in `linked`.
fn run_with_stack_trace(source: &Path, linked: &Path) -> Vec<String> {
    let trace = format!(
        "   at Xunit.Assert.Equal[T](T expected, T actual)\n   at Shop.Tests.CartTests.Adds_the_price() in {}:line {LINE_INSIDE}\n   at Shop.Shared.Linked.Reads() in {}:line {LINE_OUTSIDE}",
        source.display(),
        linked.display()
    );
    let result = json!({
        "testIdentifier": TEST_IDENTIFIER,
        "outcome": "failed",
        "durationMicroseconds": 1_500,
        "message": FAILURE,
        "stackTrace": trace,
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

/// Returns the file, the line and whether it is a link of each line of the stack trace in `window`, the state of the Test Explorer's window.
fn stack_lines(window: &Value) -> Vec<(Option<PathBuf>, Option<u64>, Option<bool>)> {
    let lines = window.pointer("/details/stackTraceLines").and_then(Value::as_array).cloned().unwrap_or_default();
    let file_of = |line: &Value| line.get("file").and_then(Value::as_str).map(PathBuf::from);
    lines.iter().map(|line| (file_of(line), line.get("line").and_then(Value::as_u64), line.get("isLink").and_then(Value::as_bool))).collect()
}

/// Returns the path of the active document and where its caret is, as an offset into its text, as `documents`, the state of the documents, says.
fn active_caret(documents: &Value) -> Option<(PathBuf, u64)> {
    let active = documents.get("active")?.as_str()?;
    let document = documents.get("documents")?.as_array()?.iter().find(|document| document.get("path").and_then(Value::as_str) == Some(active))?;
    Some((PathBuf::from(active), document.pointer("/state/selection/head")?.as_u64()?))
}

/// Covers TESTEXP-052, TESTEXP-112 and TESTEXP-115 through MCP: an agent reads the lines of the stack trace of a failed test in the state of the window,
/// without the line inside the test framework; it goes to a link in the solution's folder with the command, which opens the file at the line; and a link
/// to a file outside its folders is refused to it and opens nothing.
#[test]
fn serve_mcp_when_an_agent_goes_to_an_entry_of_a_stack_trace_should_open_the_file_at_its_line_within_its_folders_only() {
    // Arrange
    let session = TestsSession::open(&LINE.repeat(20), run_with_stack_trace).expect("the solution opens and its test is found");
    let (source, linked) = (session.source(), session.linked());
    let started = session.run_as_a_person("test.run-all");
    let has_failed = session.wait_until(TestsSession::has_failed);
    let selected = session.call("command_test_select", &json!({ "fullNames": TEST_NAME }));
    let line_start = LINE.len().saturating_mul(LINE_INSIDE.saturating_sub(1));

    // Act
    let window = session.call("state_test-explorer_window", &json!({}));
    let outside = session.call("command_test_go-to-stack-entry", &json!({ "entry": "1" }));
    let documents_after_the_refusal = session.call("state_shell_documents", &json!({}));
    let inside = session.call("command_test_go-to-stack-entry", &json!({ "entry": "0" }));
    let expected = Some((source.clone(), u64::try_from(line_start).unwrap_or(u64::MAX)));
    let is_open_at_the_line = session.wait_until(|waiting| active_caret(&waiting.call("state_shell_documents", &json!({})).0) == expected);

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }) && has_failed, "the run of the person: {started:?}");
    assert!(!selected.1 && !window.1, "{selected:?}, {window:?}");
    let lines = vec![(Some(source), u64::try_from(LINE_INSIDE).ok(), Some(true)), (Some(linked), u64::try_from(LINE_OUTSIDE).ok(), Some(true))];
    assert_eq!(stack_lines(&window.0), lines, "{}", window.0);
    assert!(outside.1 && outside.0.get("message").and_then(Value::as_str).is_some_and(|message| !message.is_empty()), "{outside:?}");
    assert_eq!(documents_after_the_refusal.0.get("documents"), Some(&json!([])), "a document was opened: {documents_after_the_refusal:?}");
    assert!(!inside.1, "{inside:?}");
    assert!(is_open_at_the_line, "{:?}", session.call("state_shell_documents", &json!({})));
}

/// Covers TESTEXP-031 and TESTEXP-111 through MCP: an agent opens the file of a test and puts the caret into the test. Run Tests is refused to it with the
/// permission that is missing, and nothing runs. A person then runs the same command, and it runs the test at the caret that the agent has put there.
#[test]
fn serve_mcp_when_an_agent_runs_the_tests_at_the_caret_should_refuse_it_without_run_programs_and_run_them_for_a_person() {
    // Arrange
    let session = TestsSession::open(CART_TESTS, |_, _| run_lines()).expect("the solution opens and its test is found");
    let path = session.source().display().to_string();
    let offset = CART_TESTS.find("Assert").unwrap_or_default().to_string();
    let opened = session.call("command_file_open-file", &json!({ "path": path }));
    let placed = session.call("command_editor_set-selection", &json!({ "anchor": offset, "head": offset }));
    let hosts_before = session.started_hosts();

    // Act
    let refused = session.call("command_editor_run-tests", &json!({}));
    for _ in 0..200 {
        session.pass_time();
    }
    let after_the_refusal = (session.call("state_test-explorer_run", &json!({})), session.started_hosts(), session.has_failed());
    let for_a_person = session.run_as_a_person("editor.run-tests");
    let has_run = session.wait_until(TestsSession::has_failed);

    // Assert
    assert!(!opened.1 && !placed.1, "{opened:?}, {placed:?}");
    assert!(is_refused(Some(&refused), "Run Programs"), "{refused:?}");
    let ((run, is_error), hosts, has_failed) = after_the_refusal;
    assert!(!is_error && run.get("isRunning") == Some(&json!(false)) && run.get("last") == Some(&Value::Null), "a run was started: {run}");
    assert_eq!((hosts, has_failed), (hosts_before, false), "something ran for the agent");
    assert!(matches!(for_a_person, CommandOutcome::Started { .. }), "{for_a_person:?}");
    assert!(has_run, "the test at the caret did not run for the person: {:?}", session.call("state_test-explorer_run", &json!({})));
}
