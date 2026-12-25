//! Integration tests for Run Tests in the text editor of the desktop app (TESTEXP-031): Ctrl+R, T pressed in a C# text runs the tests at the caret, with
//! the types and methods that the editor itself knows of the text, against a real workbench whose hosts a program plays.

use std::{error::Error, fs};

use gpui::VisualTestContext;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::test_explorer_shell::{
    ADDS, COUNTS, LINKED, REMOVES, RUN, SHOP_TESTS, ShopFiles, TESTS, TestsShell, discovered, discovery_lines, objects_holding, result_of, results_line,
    run_response_line, run_started_line,
};

/// Run Tests of the editor's context menu.
const RUN_TESTS: &str = "editor.run-tests";

/// The fully qualified name of a test of the class `PriceTests`, whose source is in the file of `CartTests` too.
const ROUNDS: &str = "Shop.Tests.PriceTests.Rounds";

/// What identifies that test for the host.
const ROUNDS_IDENTIFIER: &str = "shop-tests|net10.0|5";

/// The text of the file of `CartTests`: two of its tests, a method that is no test, and a class without tests.
const CART_TESTS: &str = "\
namespace Shop.Tests;

public class CartTests
{
    [Fact]
    public void Adds_the_price()
    {
        Assert.Equal(3, 1 + 2);
    }

    [Fact]
    public void Removes_an_item()
    {
    }

    private static int Helper()
    {
        return 1;
    }
}

public class Unrelated
{
    // nothing is tested here
}
";

/// Returns what a host says of the test [`ROUNDS`] when it finds it: a test of another class in the file of `CartTests` among `files`.
fn rounds(files: &ShopFiles) -> Value {
    json!({
        "identifier": ROUNDS_IDENTIFIER,
        "fullyQualifiedName": ROUNDS,
        "name": "Rounds",
        "namespaceName": "Shop.Tests",
        "className": "PriceTests",
        "methodName": "Rounds",
        "sourcePath": files.cart_tests(),
        "sourceLine": 30,
        "traits": [],
    })
}

/// Returns the lines of a run in which each of the five tests passes. A result for a test that the run does not cover is left out by Rustide, so the
/// tests with a result are those that were asked for.
fn run_of_all() -> Vec<String> {
    let identifiers = [ADDS.identifier, REMOVES.identifier, COUNTS.identifier, LINKED.identifier, ROUNDS_IDENTIFIER];
    let results = identifiers.map(|identifier| result_of(identifier, "passed", None));
    vec![run_started_line(5), results_line(&identifiers, &results), run_response_line("completed")]
}

/// Opens the solution with its five tests, writes [`CART_TESTS`] to the file of `CartTests`, opens the main window and that file in the text editor, and
/// puts the caret where `marker` begins in the text.
///
/// # Errors
///
/// Returns why the solution, the window or the file did not open.
fn shell_with_caret_at(marker: &str) -> Result<(TestsShell, VisualTestContext), Box<dyn Error>> {
    let discovery = |files: &ShopFiles| {
        let mut tests = SHOP_TESTS.map(|test| discovered(test, files)).to_vec();
        tests.push(rounds(files));
        discovery_lines(files, &[tests])
    };
    let shell = TestsShell::open_answering(discovery, ROUNDS, &run_of_all())?;
    let file = shell.files.cart_tests();
    fs::write(&file, CART_TESTS)?;
    let window = shell.open_window().ok_or("the main window did not open")?;
    let path = file.to_string_lossy().into_owned();
    let offset = CART_TESTS.find(marker).ok_or("the text has no such place")?.to_string();
    let opened = shell.run("file.open-file", &[("path", &path)]);
    let placed = shell.run("editor.set-selection", &[("path", &path), ("anchor", &offset), ("head", &offset)]);
    if opened != CommandOutcome::Completed || placed != CommandOutcome::Completed {
        return Err(format!("the file did not open with the caret in it: {opened:?}, {placed:?}").into());
    }
    Ok((shell, window))
}

/// Returns which of the tests `ADDS`, `REMOVES`, `COUNTS`, `LINKED` and [`ROUNDS`] have passed, in this order.
fn passed_tests(shell: &TestsShell) -> [bool; 5] {
    let tests = shell.state(TESTS);
    [ADDS.full_name, REMOVES.full_name, COUNTS.full_name, LINKED.full_name, ROUNDS]
        .map(|name| objects_holding(&tests, name).first().and_then(|row| row.get("state")) == Some(&json!("passed")))
}

/// Covers TESTEXP-031: Ctrl+R, T pressed in the text editor runs the test whose method the caret is in; all tests of the class when the caret is in a
/// method that is no test; and all tests of the file when the caret is before the classes or in a class without tests. The class and the method are those
/// that the editor knows of the C# text, and the tests of a class are found by its name, also those whose method is not in the text.
#[test]
fn simulate_keystrokes_when_ctrl_r_t_is_pressed_in_the_editor_should_run_the_tests_at_the_caret() {
    // Arrange
    let cases = [
        ("in a test method", "Assert.Equal", [true, false, false, false, false]),
        ("in a method that is no test", "return 1", [true, true, true, false, false]),
        ("before the classes", "namespace", [true, true, true, false, true]),
        ("in a class without tests", "// nothing", [true, true, true, false, true]),
    ];

    for (case, marker, expected) in cases {
        let (shell, mut window) = shell_with_caret_at(marker).expect("the file opens in the editor");

        // Act
        window.simulate_keystrokes("ctrl-r t");
        window.run_until_parked();
        let has_ended = shell.wait_for_the_end_of_the_run();

        // Assert
        assert!(has_ended, "case: {case}: no run ended: {} with the hosts {:?}", shell.state(RUN), shell.started_hosts());
        assert_eq!(passed_tests(&shell), expected, "case: {case}: {}", shell.state(TESTS));
    }
}

/// Covers TESTEXP-031 and TESTEXP-115: Run Tests reads the text of the active document, so an agent that may run programs is still refused it while that
/// document is of a file outside its folders, and nothing runs; with a document of a file in the solution's folder it starts the run. This is the
/// implementer's check; the tests of what keeps an agent within its limits come from a test author (AGENTS.md rule 48).
#[test]
fn run_tests_when_the_active_document_is_outside_the_folders_of_an_agent_should_refuse_the_agent_and_run_nothing() {
    // Arrange
    let (shell, _window) = shell_with_caret_at("Assert.Equal").expect("the file opens in the editor");
    let every_permission = shell.every_permission();
    let outside = shell.files.linked_tests().to_string_lossy().into_owned();
    let inside = shell.files.cart_tests().to_string_lossy().into_owned();
    let opened = shell.run("file.open-file", &[("path", &outside)]);
    let before = (shell.state(RUN), shell.started_hosts());

    // Act
    let refused = shell.run_as_agent(&every_permission, RUN_TESTS, &[]);
    shell.settle();
    let after_the_refusal = (shell.state(RUN), shell.started_hosts());
    let activated = shell.run("window.activate-document", &[("path", &inside)]);
    shell.switch_on(&every_permission);
    let within = shell.run_as_agent(&every_permission, RUN_TESTS, &[]);
    let has_ended = shell.wait_for_the_end_of_the_run();

    // Assert
    assert_eq!((opened, activated), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(matches!(&refused, CommandOutcome::Failed { message } if !message.is_empty()), "{refused:?}");
    assert_eq!(after_the_refusal, before, "something ran for the agent");
    assert!(matches!(within, CommandOutcome::Started { .. }), "{within:?}");
    assert!(has_ended, "no run ended: {} with the hosts {:?}", shell.state(RUN), shell.started_hosts());
    assert_eq!(passed_tests(&shell), [true, false, false, false, false], "{}", shell.state(TESTS));
}

/// Covers TESTEXP-031, EDCTX-001 and EDCTX-004: with the Test Explorer in the app, Run Tests of the editor's context menu is implemented, with its keys
/// and its icon, while Debug Tests beside it still does nothing. A person runs it as a command too, and it starts a run.
#[test]
fn context_menu_when_the_test_explorer_is_there_should_show_run_tests_as_implemented_and_run_it() {
    // Arrange
    let (shell, _window) = shell_with_caret_at("Assert.Equal").expect("the file opens in the editor");
    let documents = shell.state("shell.documents");
    let rows = documents.pointer("/documents/0/state/contextMenu").and_then(Value::as_array).cloned().unwrap_or_default();
    let row_of = |id: &str| rows.iter().find(|row| row.get("command") == Some(&json!(id))).cloned().unwrap_or_default();

    // Act
    let outcome = shell.run(RUN_TESTS, &[]);
    let has_ended = shell.wait_for_the_end_of_the_run();

    // Assert
    let run_tests = row_of(RUN_TESTS);
    assert_eq!(
        (run_tests.get("label"), run_tests.get("shortcut"), run_tests.get("isImplemented")),
        (Some(&json!("Run Tests")), Some(&json!("Ctrl+R, T")), Some(&json!(true))),
        "{run_tests}"
    );
    assert_eq!(row_of("editor.debug-tests").get("isImplemented"), Some(&json!(false)));
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(has_ended, "no run ended: {} with the hosts {:?}", shell.state(RUN), shell.started_hosts());
    assert_eq!(passed_tests(&shell), [true, false, false, false, false], "{}", shell.state(TESTS));
}
