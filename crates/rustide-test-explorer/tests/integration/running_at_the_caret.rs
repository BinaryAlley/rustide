//! Integration tests for Run Tests in a text (TESTEXP-031): the run takes the tests of the method, the class or the file around the caret of the active
//! document. A fake host plays the process, and the document's types and members are those that a test names for its text.

use std::{ops::Range, sync::Arc};

use rustide_commands::{CommandArguments, CommandAvailability, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::{NavigationMember, NavigationOutline, NavigationType, StructureProvider, fixtures::FakeNavigationProvider};
use rustide_host_protocol::TestOutcome;
use rustide_language::{Accessibility, CompletionItemKind};
use rustide_test_explorer::TestItem;
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    running_tests::{has_ended, identifiers_of, play_run, shell_with_found_tests},
    test_explorer_shell::{RUN_STATE, SCORE_TESTS, TestExplorerShell},
    test_host::{asked_identifiers, run_request},
};

/// Run Tests of the editor's context menu, which Ctrl+R, T runs in a text.
const RUN_AT_CARET: &str = "editor.run-tests";

/// A file of the test project that no test is in.
const OTHER_FILE: &str = if cfg!(windows) { "C:/shop/Shop.Tests/Prices.cs" } else { "/shop/Shop.Tests/Prices.cs" };

/// The text of the file of `ScoreTests`. Its lines are those that [`outline`] names.
const TEXT: &str = "\
namespace Shop.Tests.Orders;

public class ScoreTests
{
    public void Counts(int points)
    {
    }

    private static int Helper()
    {
        return 1;
    }

    public void Starts_at_zero()
    {
    }

    public class Inner
    {
    }
}

public class Unrelated
{
}
";

/// The lines of [`TEXT`], counted from 0, in which the caret is put: in the method with two cases, in the method that is no test, between two methods, in the
/// class inside the class of the tests, before the first class and in a class without tests.
const IN_COUNTS: usize = 5;
/// See [`IN_COUNTS`].
const IN_HELPER: usize = 10;
/// See [`IN_COUNTS`].
const BETWEEN_METHODS: usize = 7;
/// See [`IN_COUNTS`].
const IN_THE_INNER_CLASS: usize = 18;
/// See [`IN_COUNTS`].
const BEFORE_THE_CLASSES: usize = 0;
/// See [`IN_COUNTS`].
const IN_THE_OTHER_CLASS: usize = 23;

/// The names of the tests of the class `ScoreTests`, which are all tests of its file.
const OF_THE_CLASS: [&str; 3] = ["Counts(points: 1)", "Counts(points: 2)", "Starts_at_zero"];

/// Returns the part of `snapshot` from the start of the line `first` to the end of the line `last`, both counted from 0.
fn lines(snapshot: &TextSnapshot, first: usize, last: usize) -> Range<ByteOffset> {
    let start = snapshot.line_start(LineIndex::new(first)).unwrap_or_else(|| snapshot.length());
    start..snapshot.line_end(LineIndex::new(last)).unwrap_or_else(|| snapshot.length())
}

/// Returns the method named `name` that is declared in the lines `first` to `last` of `snapshot`.
fn method(snapshot: &TextSnapshot, name: &str, first: usize, last: usize) -> NavigationMember {
    NavigationMember {
        signature: format!("{name}()"),
        name: name.to_owned(),
        kind: CompletionItemKind::Method,
        accessibility: Accessibility::Public,
        declaration: lines(snapshot, first, last),
        name_range: lines(snapshot, first, first),
    }
}

/// Returns the class with the full name `full_name` that is declared in the lines `first` to `last` of `snapshot` with `members`.
fn class(snapshot: &TextSnapshot, full_name: &str, first: usize, last: usize, members: Vec<NavigationMember>) -> NavigationType {
    NavigationType {
        full_name: full_name.to_owned(),
        kind: CompletionItemKind::Class,
        accessibility: Accessibility::Public,
        declaration: lines(snapshot, first, last),
        name: lines(snapshot, first, first),
        members,
    }
}

/// Returns the types and members of [`TEXT`], as the navigation bar lists them.
fn outline(snapshot: &TextSnapshot) -> NavigationOutline {
    let methods = vec![method(snapshot, "Counts", 4, 6), method(snapshot, "Helper", 8, 11), method(snapshot, "Starts_at_zero", 13, 15)];
    let types = vec![
        class(snapshot, "Shop.Tests.Orders.ScoreTests", 2, 20, methods),
        class(snapshot, "Shop.Tests.Orders.ScoreTests.Inner", 17, 19, Vec::new()),
        class(snapshot, "Shop.Tests.Orders.Unrelated", 22, 24, Vec::new()),
    ];
    NavigationOutline::new(types, snapshot)
}

/// Returns what knows the types and members of [`TEXT`].
fn structure() -> Arc<dyn StructureProvider> {
    Arc::new(FakeNavigationProvider::new(outline))
}

/// Runs the tests at the caret, which is in the line `line` of the open document, plays the host that runs the tests named `expected`, and returns the
/// identifiers of the tests that the host was asked for.
fn asked_at(shell: &mut TestExplorerShell, tests: &[TestItem], line: usize, expected: &[&str]) -> Option<Vec<String>> {
    shell.put_caret(line, 4);
    let outcome = shell.run(RUN_AT_CARET, &[]);
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "line {line}: {outcome:?}");
    let request = play_run(shell, tests, expected, TestOutcome::Passed);
    run_request(&request).and_then(asked_identifiers)
}

/// Covers TESTEXP-031: with the caret in a test method, the run takes that test, with every case of it, and no other.
#[test]
fn run_at_caret_when_the_caret_is_in_a_test_method_should_run_every_case_of_that_test_only() {
    // Arrange
    let (mut shell, tests) = shell_with_found_tests();
    shell.open_document_with(SCORE_TESTS, TEXT, Some(structure()));
    shell.put_caret(IN_COUNTS, 4);
    let cases = ["Counts(points: 1)", "Counts(points: 2)"];

    // Act
    let outcome = shell.run(RUN_AT_CARET, &[]);
    let request = play_run(&shell, &tests, &cases, TestOutcome::Passed);

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert_eq!(run_request(&request).and_then(asked_identifiers), Some(identifiers_of(&tests, &cases)));
    let states = shell.fields("state");
    let state_of = |test: &str| states.iter().find(|(name, _)| name == test).map(|(_, state)| state.clone());
    assert_eq!(OF_THE_CLASS.map(state_of), [Some(json!("passed")), Some(json!("passed")), Some(json!("notRun"))]);
    assert_eq!(shell.last_run("ending"), json!("finished"));
}

/// Covers TESTEXP-031: with the caret in the class and in no test method, the run takes all tests of the class: between two methods, and in a method that
/// is no test.
#[test]
fn run_at_caret_when_the_caret_is_in_no_test_method_should_run_all_tests_of_the_class() {
    // Arrange
    let (mut shell, tests) = shell_with_found_tests();
    shell.open_document_with(SCORE_TESTS, TEXT, Some(structure()));

    // Act
    let between_methods = asked_at(&mut shell, &tests, BETWEEN_METHODS, &OF_THE_CLASS);
    let in_a_method_that_is_no_test = asked_at(&mut shell, &tests, IN_HELPER, &OF_THE_CLASS);

    // Assert
    assert_eq!(between_methods, Some(identifiers_of(&tests, &OF_THE_CLASS)));
    assert_eq!(in_a_method_that_is_no_test, Some(identifiers_of(&tests, &OF_THE_CLASS)));
}

/// Covers TESTEXP-031: with the caret outside of a class, or in a class that has no tests, the run takes all tests of the file. It takes them too when
/// nothing knows the types of the text.
#[test]
fn run_at_caret_when_the_caret_is_in_no_class_with_tests_should_run_all_tests_of_the_file() {
    // Arrange
    let (mut shell, tests) = shell_with_found_tests();
    shell.open_document_with(SCORE_TESTS, TEXT, Some(structure()));

    // Act
    let before_the_classes = asked_at(&mut shell, &tests, BEFORE_THE_CLASSES, &OF_THE_CLASS);
    let in_a_class_without_tests = asked_at(&mut shell, &tests, IN_THE_OTHER_CLASS, &OF_THE_CLASS);
    let in_a_class_inside_without_tests = asked_at(&mut shell, &tests, IN_THE_INNER_CLASS, &OF_THE_CLASS);
    shell.open_document_with(SCORE_TESTS, TEXT, None);
    let without_known_types = asked_at(&mut shell, &tests, IN_COUNTS, &OF_THE_CLASS);

    // Assert
    let of_the_file = Some(identifiers_of(&tests, &OF_THE_CLASS));
    assert_eq!(before_the_classes, of_the_file);
    assert_eq!(in_a_class_without_tests, of_the_file);
    assert_eq!(in_a_class_inside_without_tests, of_the_file);
    assert_eq!(without_known_types, of_the_file);
}

/// Covers TESTEXP-031 and TESTEXP-110: when neither a method nor a class nor the file around the caret holds a test, the run ends at once, without a host,
/// and says that it ran nothing.
#[test]
fn run_at_caret_when_the_file_has_no_test_should_end_the_run_without_tests() {
    // Arrange
    let (mut shell, _tests) = shell_with_found_tests();
    shell.open_document_with(OTHER_FILE, "namespace Shop.Tests;\n", None);

    // Act
    let outcome = shell.run(RUN_AT_CARET, &[]);
    let is_over = has_ended(&shell);

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(is_over, "{}", shell.state(RUN_STATE));
    assert_eq!(shell.last_run("ending"), json!("noTests"));
    assert!(shell.window_state("statusLine").as_str().is_some_and(|text| text.starts_with("No tests were run")));
    assert_eq!(shell.build_hold(), None);
}

/// Covers TESTEXP-031 and AGENTS.md rule 30: without an active document that shows text, the command fails with a sentence and starts no run: when no
/// document is open, and when the active one has no text yet.
#[test]
fn run_at_caret_when_no_document_shows_text_should_fail_and_start_no_run() {
    // Arrange
    let (mut shell, _tests) = shell_with_found_tests();

    // Act
    let without_a_document = shell.run(RUN_AT_CARET, &[]);
    drop(shell.open_document(SCORE_TESTS));
    let without_a_text = shell.run(RUN_AT_CARET, &[]);

    // Assert
    for (case, outcome) in [("no document", without_a_document), ("no text", without_a_text)] {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.ends_with('.')), "{case}: {outcome:?}");
    }
    assert_eq!((shell.run_state("isRunning"), shell.run_state("last")), (json!(false), Value::Null));
}

/// Covers TESTEXP-031, TESTEXP-014 and TESTEXP-035: the command can run while a solution is open and no run goes on, like Run.
#[test]
fn run_at_caret_when_no_solution_is_open_or_a_run_goes_on_should_not_be_enabled() {
    // Arrange
    let mut without_solution = TestExplorerShell::new().expect("the shell can be set up");
    without_solution.open_document_with(SCORE_TESTS, TEXT, Some(structure()));
    let (mut shell, tests) = shell_with_found_tests();
    shell.open_document_with(SCORE_TESTS, TEXT, Some(structure()));
    shell.put_caret(IN_COUNTS, 4);

    // Act
    let outside_a_solution = (without_solution.is_enabled(RUN_AT_CARET), without_solution.run(RUN_AT_CARET, &[]));
    let before_a_run = shell.is_enabled(RUN_AT_CARET);
    let first = shell.run(RUN_AT_CARET, &[]);
    let during_a_run = (shell.is_enabled(RUN_AT_CARET), shell.run(RUN_AT_CARET, &[]));
    drop(play_run(&shell, &tests, &["Counts(points: 1)", "Counts(points: 2)"], TestOutcome::Passed));
    let after_the_run = shell.is_enabled(RUN_AT_CARET);

    // Assert
    assert!(matches!(outside_a_solution, (false, CommandOutcome::Failed { .. })), "{outside_a_solution:?}");
    assert!(before_a_run && after_the_run);
    assert_eq!(first, CommandOutcome::Started { operation: 1 });
    assert!(matches!(during_a_run, (false, CommandOutcome::Failed { .. })), "{during_a_run:?}");
    assert_eq!(shell.last_run("number"), json!(1), "one run was started");
}

/// Covers TESTEXP-031, TESTEXP-111 and EDCTX-001: the command is the row Run Tests of the editor's context menu, with its keys in a text and its icon, and
/// it works. It runs programs, so an agent that may not run programs is refused it, and nothing is run.
#[test]
fn run_at_caret_when_an_agent_may_not_run_programs_should_be_refused() {
    // Arrange
    let (mut shell, _tests) = shell_with_found_tests();
    shell.open_document_with(SCORE_TESTS, TEXT, Some(structure()));
    shell.put_caret(IN_COUNTS, 4);
    let (id, no_arguments) = (CommandId::new(RUN_AT_CARET), CommandArguments::default());

    // Act
    let command = shell.context.read(|app| CommandDispatcher::command(app, id));
    let needs = shell.context.read(|app| {
        let needed = command.as_ref().map(|registered| CommandDispatcher::agent_needs(app, registered, &no_arguments));
        needed.map(|permissions| permissions.map(|all| all.iter().map(|permission| permission.name).collect::<Vec<_>>()))
    });
    let outcome = shell
        .context
        .update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(id, &no_arguments, agent_app)));

    // Assert
    let shown = command.map(|registered| (registered.label, registered.shortcut, registered.shortcut_context, registered.icon, registered.availability));
    assert_eq!(shown, Some(("Run Tests", Some("Ctrl+R, T"), Some("Editor"), Some("run-tests"), CommandAvailability::Available)));
    assert_eq!(needs, Some(Ok(vec!["Run Programs"])));
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!((shell.run_state("isRunning"), shell.run_state("last")), (json!(false), Value::Null));
}
