//! Integration tests for the stack trace in the details of a failed test (TESTEXP-052): which of its lines are shown, which are links, and opening one.

use std::path::{Path, PathBuf};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_test_explorer::{TestReport, TestState};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::{Value, json};

use crate::test_explorer_shell::{SELECT, TestExplorerShell, WINDOW_STATE, click, report_of, sample_tests, selector, text_in};

/// The command that opens the file of a line of the stack trace: of the line `entry` among those shown, for the selected test or the one that `row` names.
const GO_TO_STACK_ENTRY: &str = "test.go-to-stack-entry";

/// The test that failed in these tests.
const FAILED: &str = "Counts(points: 2)";

/// The line of a stack trace that the runtime writes between two parts of it.
const SEPARATOR: &str = "--- End of stack trace from previous location ---";

/// A line of a stack trace that names no file.
const WITHOUT_FILE: &str = "   at System.RuntimeMethodHandle.InvokeMethod(Object target, Void** arguments, Signature sig, Boolean isConstructor)";

/// Returns the file `file` of the project `project` of the sample solution, which the solution holds.
fn solution_file(project: &str, file: &str) -> PathBuf {
    SampleSolutionLoad::new().project_file(project, file)
}

/// Returns a file that lies in the folder of a project of the sample solution, and that no project holds.
fn file_beside_the_solution() -> PathBuf {
    solution_file("Sample.Library", "obj/Generated.cs")
}

/// Returns the line of a stack trace for `method` in the line `line` of `file`, as .NET writes it.
fn entry_in(method: &str, file: &Path, line: u32) -> String {
    format!("   at {method} in {}:line {line}", file.display())
}

/// Returns the lines of the stack trace of these tests: two of test frameworks, which are left out, two in files of the solution, one in a file that no
/// project holds, a separator and one without a file.
fn trace_lines() -> [String; 7] {
    [
        "   at Xunit.Assert.Equal[T](T expected, T actual) in /_/src/xunit.assert/Asserts/EqualityAsserts.cs:line 79".to_owned(),
        entry_in("Sample.Library.Services.OrderService.Total(Int32 count)", &solution_file("Sample.Library", "Services/OrderService.cs"), 14),
        entry_in("Sample.Library.Tests.OrderServiceTests.Counts(Int32 points)", &solution_file("Sample.Library.Tests", "OrderServiceTests.cs"), 31),
        entry_in("Sample.Generated.Helper.Run()", &file_beside_the_solution(), 7),
        SEPARATOR.to_owned(),
        WITHOUT_FILE.to_owned(),
        "   at NUnit.Framework.Internal.Commands.TestMethodCommand.Execute(TestExecutionContext context)".to_owned(),
    ]
}

/// Returns the shell with the sample tests, of which [`FAILED`] failed with the stack trace `trace` and is selected.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
fn shell_with_trace(trace: &str) -> TestExplorerShell {
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let failed = TestReport { stack_trace: Some(trace.to_owned()), ..report_of(&tests, FAILED, TestState::Failed, 1_000, Some("Expected 2 but was 1.")) };
    shell.report(vec![failed, report_of(&tests, "Starts_at_zero", TestState::Passed, 1_000, None)]);
    shell.select(FAILED, "only");
    shell
}

/// Returns the lines of the stack trace that the details show, as the window's state lists them: the text, the file, the line and whether it is a link.
fn shown_lines(shell: &TestExplorerShell) -> Vec<(String, Value, Value, Value)> {
    lines_in(&shell.window_state("details"))
}

/// Returns the lines of the stack trace that `details` list, which are the details in a state of the window, as [`shown_lines`] does.
fn lines_in(details: &Value) -> Vec<(String, Value, Value, Value)> {
    let field = |line: &Value, name: &str| line.get(name).cloned().unwrap_or_default();
    let lines = details.get("stackTraceLines").and_then(Value::as_array).cloned().unwrap_or_default();
    lines.iter().map(|line| (text_in(line, "text"), field(line, "file"), field(line, "line"), field(line, "isLink"))).collect()
}

/// Returns what the state says of a line with the text `text` that names the line `line` of `file`, and is a link or not.
fn line_in(text: &str, file: &Path, line: u32, is_link: bool) -> (String, Value, Value, Value) {
    (text.to_owned(), json!(file.display().to_string()), json!(line), json!(is_link))
}

/// Returns what the state says of a line with the text `text` that names no file.
fn plain_line(text: &str) -> (String, Value, Value, Value) {
    (text.to_owned(), Value::Null, Value::Null, json!(false))
}

/// Covers TESTEXP-052: the details list the lines of the stack trace as the test framework wrote them, without those inside a test framework; a line in a
/// file of the solution is a link, and one in another file or without a file is not. The whole text stays in the state beside them.
#[test]
fn window_state_when_the_selected_test_has_a_stack_trace_should_list_its_lines_and_mark_those_in_files_of_the_solution_as_links() {
    // Arrange
    let lines = trace_lines();
    let trace = lines.join("\n");

    // Act
    let shell = shell_with_trace(&trace);

    // Assert
    let [_, in_the_service, in_the_tests, beside, separator, without_file, _] = &lines;
    let expected = vec![
        line_in(in_the_service, &solution_file("Sample.Library", "Services/OrderService.cs"), 14, true),
        line_in(in_the_tests, &solution_file("Sample.Library.Tests", "OrderServiceTests.cs"), 31, true),
        line_in(beside, &file_beside_the_solution(), 7, false),
        plain_line(separator),
        plain_line(without_file),
    ];
    assert_eq!(shown_lines(&shell), expected);
    assert_eq!(text_in(&shell.window_state("details"), "stackTrace"), trace);
}

/// Covers TESTEXP-052: a test without a stack trace has no lines of one, and neither has a group.
#[test]
fn window_state_when_the_selected_row_has_no_stack_trace_should_list_no_lines() {
    // Arrange
    let shell = shell_with_trace(&trace_lines().join("\n"));

    // Act
    shell.select("Starts_at_zero", "only");
    let of_a_passed_test = shell.window_state("details");
    shell.select("ScoreTests (3)", "only");
    let of_a_group = shell.window_state("details");

    // Assert
    assert_eq!(of_a_passed_test.get("stackTraceLines"), Some(&json!([])));
    assert_eq!(of_a_group.get("stackTraceLines"), None);
}

/// Covers TESTEXP-052: the command opens the file of a line that is a link, with the caret on the line it names, for the selected test and for the row it
/// is given.
#[test]
fn go_to_stack_entry_when_the_line_is_a_link_should_open_its_file_at_the_line() {
    // Arrange
    let shell = shell_with_trace(&trace_lines().join("\n"));
    let nothing_open = shell.active_document();

    // Act
    let by_selection = (shell.run(GO_TO_STACK_ENTRY, &[("entry", "1")]), shell.active_document());
    shell.select("Starts_at_zero", "only");
    let by_row = (shell.run(GO_TO_STACK_ENTRY, &[("row", &shell.key_of(FAILED)), ("entry", "0")]), shell.active_document());

    // Assert
    assert_eq!(nothing_open, None);
    assert_eq!(by_selection, (CommandOutcome::Completed, Some((solution_file("Sample.Library.Tests", "OrderServiceTests.cs"), 30))));
    assert_eq!(by_row, (CommandOutcome::Completed, Some((solution_file("Sample.Library", "Services/OrderService.cs"), 13))));
}

/// Covers TESTEXP-052 and AGENTS.md rule 30: for a line that is no link, a line that is not there, a test without a stack trace and a group, the command
/// fails with a sentence and opens nothing.
#[test]
fn go_to_stack_entry_when_the_line_is_no_link_should_fail_and_open_nothing() {
    // Arrange
    let shell = shell_with_trace(&trace_lines().join("\n"));
    let (failed, passed, group) = (shell.key_of(FAILED), shell.key_of("Starts_at_zero"), shell.key_of("ScoreTests (3)"));
    let cases: [(&str, Vec<(&str, &str)>); 9] = [
        ("a file that no project holds", vec![("entry", "2")]),
        ("a line without a file", vec![("entry", "4")]),
        ("a line that is not there", vec![("entry", "5")]),
        ("a negative number", vec![("entry", "-1")]),
        ("no number", vec![("entry", "first")]),
        ("an empty text", vec![("entry", "")]),
        ("no entry", vec![("row", failed.as_str())]),
        ("a test without a stack trace", vec![("row", passed.as_str()), ("entry", "0")]),
        ("a group", vec![("row", group.as_str()), ("entry", "0")]),
    ];

    for (case, arguments) in cases {
        // Act
        let outcome = shell.run(GO_TO_STACK_ENTRY, &arguments);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{case}: {outcome:?}");
    }
    assert_eq!(shell.active_document(), None);
}

/// Covers TESTEXP-052: a click on a line that is a link opens its file at the line, and a line that is no link is not drawn as one.
#[test]
fn click_when_a_line_of_the_stack_trace_is_a_link_should_open_its_file() {
    // Arrange
    let mut shell = shell_with_trace(&trace_lines().join("\n"));
    let mut window = shell.open_window();
    let link_of = |entry: usize| selector(format!("test-explorer-details-stack-entry-{entry}"));

    // Act
    let drawn_as_links = [0, 1, 2, 3, 4].map(|entry| window.debug_bounds(link_of(entry)).is_some());
    click(&mut window, link_of(0));

    // Assert
    assert_eq!(drawn_as_links, [true, true, false, false, false]);
    assert_eq!(shell.active_document(), Some((solution_file("Sample.Library", "Services/OrderService.cs"), 13)));
}

/// Covers TESTEXP-052 and AGENTS.md rule 24: a result that is shown for the first time shows its lines at once, as plain text until the solution was asked
/// about their files on another thread, and a line can be opened before that.
#[test]
fn window_state_when_a_stack_trace_is_shown_for_the_first_time_should_show_its_lines_before_the_solution_was_asked() {
    // Arrange
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    shell.report(vec![TestReport { stack_trace: Some(trace_lines().join("\n")), ..report_of(&tests, FAILED, TestState::Failed, 1_000, None) }]);
    let row = shell.key_of(FAILED);

    // Act
    let (at_once, opened) = shell.context.update(|app| {
        CommandDispatcher::run(CommandId::new(SELECT), &CommandArguments::default().with("row", row), app);
        let state = StateRegistry::read(app, WINDOW_STATE).unwrap_or_default();
        let opened = CommandDispatcher::run(CommandId::new(GO_TO_STACK_ENTRY), &CommandArguments::default().with("entry", "0"), app);
        (state.get("details").map(lines_in).unwrap_or_default(), opened)
    });
    shell.context.run_until_parked();
    let soon = shown_lines(&shell);

    // Assert
    let is_link = |lines: &[(String, Value, Value, Value)]| lines.iter().map(|line| line.3 == json!(true)).collect::<Vec<bool>>();
    assert_eq!(is_link(&at_once), [false; 5], "the solution was asked on the user interface thread");
    assert_eq!(is_link(&soon), [true, true, false, false, false]);
    assert!(at_once.iter().map(|line| &line.0).eq(soon.iter().map(|line| &line.0)), "the texts stay");
    assert_eq!((opened, shell.active_document()), (CommandOutcome::Completed, Some((solution_file("Sample.Library", "Services/OrderService.cs"), 13))));
}

/// Covers TESTEXP-052: whether a line is a link follows the solution. When a project does not hold the file any more, the line is plain text, in the state
/// and in the window, and the command does not open it.
#[test]
fn window_state_when_a_project_does_not_hold_the_file_any_more_should_not_list_the_line_as_a_link() {
    // Arrange
    let tests = sample_tests();
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let load = shell.open_solution_and_keep_the_load(CommandOrigin::User);
    shell.find(tests.clone());
    let trace = trace_lines().join("\n");
    shell.report(vec![TestReport { stack_trace: Some(trace), ..report_of(&tests, FAILED, TestState::Failed, 1_000, None) }]);
    shell.select(FAILED, "only");
    let mut window = shell.open_window();
    let link = selector("test-explorer-details-stack-entry-0".to_owned());
    let is_link = |asked: &TestExplorerShell| shown_lines(asked).first().map(|line| line.3.clone());
    let before = (is_link(&shell), window.debug_bounds(link).is_some());

    // Act
    load.evaluate_project_with("Sample.Library", &["customer.json"]);
    window.run_until_parked();
    let after = (is_link(&shell), window.debug_bounds(link).is_some());
    let opened = shell.run(GO_TO_STACK_ENTRY, &[("entry", "0")]);

    // Assert
    assert_eq!(before, (Some(json!(true)), true));
    assert_eq!(after, (Some(json!(false)), false));
    assert!(matches!(opened, CommandOutcome::Failed { .. }), "{opened:?}");
    assert_eq!(shell.active_document(), None);
}
