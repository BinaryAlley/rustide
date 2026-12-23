//! Integration tests for tests and results that a hostile or broken test project reports (TESTEXP-020 to TESTEXP-023, AGENTS.md rule 40).

use std::path::PathBuf;

use rustide_commands::CommandOutcome;
use rustide_test_explorer::{
    TestItem, TestReport, TestState,
    fixtures::{TestItemFixture, TestItemOverrides},
};
use rustide_testkit::Override;
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::{Value, json};

use crate::test_explorer_shell::{EXPAND_ALL, GO_TO_TEST, PROJECT, SELECT, TestExplorerShell, report_of, sample_tests, text_in};

/// Returns a test of [`PROJECT`] without a class that the list names `name`.
fn named(fixture: &mut TestItemFixture, name: &str) -> TestItem {
    fixture.create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(PROJECT)),
        target_framework: Override::Fixed("net11.0".to_owned()),
        namespace_name: Override::Fixed(None),
        class_name: Override::Fixed(None),
        method_name: Override::Fixed(None),
        name: Override::Fixed(name.to_owned()),
        fully_qualified_name: Override::Fixed(name.to_owned()),
        source: Override::Fixed(None),
        traits: Override::Fixed(vec![("Line\nbreak".to_owned(), "\u{202e}value\t".to_owned())]),
        ..TestItemOverrides::default()
    })
}

/// Covers TESTEXP-020 and TESTEXP-021: names with line breaks, control characters, characters that turn the direction of the text around, no characters at
/// all or very many are listed, each in one line.
#[test]
fn find_when_names_are_hostile_should_list_each_test_in_one_line() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let long_name = "x".repeat(100_000);
    let names = ["", "two\nlines\r\nand more", "\u{202e}reversed", "tab\tand\u{0}null", "<script>alert(1)</script>", long_name.as_str(), "   "];
    let tests: Vec<TestItem> = names.iter().map(|name| named(&mut fixture, name)).collect();
    let mut shell = TestExplorerShell::with_tests(tests).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);

    // Act
    let _window = shell.open_window();

    // Assert
    assert_eq!(shell.rows().len(), names.len() + 1, "the project and one row for each test");
    let cells = [shell.cells("test"), shell.cells("traits")].concat();
    assert!(cells.len() > names.len(), "{} cells", cells.len());
    assert!(cells.iter().all(|cell| !cell.contains(['\n', '\r'])), "a cell has more than one line");
    assert_eq!(text_in(&shell.counter("all"), "text"), names.len().to_string());
}

/// Covers TESTEXP-010 and TESTEXP-023: a test that is reported twice counts once, a result for a test that is not there changes nothing, and a message of
/// very many lines shows its first line only.
#[test]
fn report_when_results_are_hostile_should_keep_the_list_as_it_is() {
    // Arrange
    let tests = sample_tests();
    let doubled: Vec<TestItem> = tests.iter().chain(&tests).cloned().collect();
    let shell = TestExplorerShell::with_tests(doubled).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);
    let message = format!("first line\n{}", "more\n".repeat(50_000));
    let unknown = TestReport { test_identifier: "no such test".to_owned(), ..report_of(&tests, "Adds_the_price", TestState::Failed, 1, None) };
    let elsewhere = TestReport { project_path: PathBuf::from("/elsewhere/Other.csproj"), ..report_of(&tests, "Adds_the_price", TestState::Failed, 1, None) };
    let longest = report_of(&tests, "Removes_an_item", TestState::Failed, u64::MAX, Some(&message));
    let again = report_of(&tests, "Removes_an_item", TestState::Failed, u64::MAX, Some(&message));

    // Act
    shell.report(vec![unknown, elsewhere, longest, again]);

    // Assert
    assert_eq!(text_in(&shell.counter("all"), "text"), "5");
    assert_eq!((text_in(&shell.counter("failed"), "text"), text_in(&shell.counter("notRun"), "text")), ("1".to_owned(), "4".to_owned()));
    assert_eq!(shell.row("Removes_an_item").get("message"), Some(&json!("first line")));
    assert_eq!(text_in(&shell.row("Adds_the_price"), "state"), "notRun");
    assert!(text_in(&shell.row("CartTests (2)"), "duration").ends_with("min"), "{}", shell.row("CartTests (2)"));
}

/// Covers TESTEXP-110 and AGENTS.md rule 30: arguments that name nothing, or that no command takes, fail with a sentence and change nothing.
#[test]
fn run_when_the_arguments_are_hostile_should_fail_and_change_nothing() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let huge = "9".repeat(10_000);
    let cases: [(&'static str, Vec<(&str, &str)>); 9] = [
        (SELECT, vec![("row", "-1")]),
        (SELECT, vec![("row", huge.as_str())]),
        (SELECT, vec![("row", "")]),
        (SELECT, vec![("fullNames", "\u{0}\n\u{202e}")]),
        (SELECT, vec![("path", "C:/Windows")]),
        ("test.expand", vec![("row", "0x10")]),
        ("test.collapse", vec![("row", " 1 ")]),
        ("test.clear-results", vec![("row", "1e3")]),
        (GO_TO_TEST, vec![("row", "../../etc/passwd")]),
    ];
    let before = (shell.names(), shell.selected());

    for (command, arguments) in cases {
        // Act
        let outcome = shell.run(command, &arguments);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{command} {arguments:?}: {outcome:?}");
    }
    assert_eq!((shell.names(), shell.selected()), before);
    assert_eq!(shell.active_document(), None);
    assert_eq!(shell.window_state("openMenu"), Value::Null);
}

/// Covers TESTEXP-052, TESTEXP-130 and AGENTS.md rule 30: a stack trace of very many lines or of one very long line, with places that are none, with
/// control characters or with a file outside of the solution is shown as far as it is kept, has no link, and nothing of it can be opened.
#[test]
fn report_when_a_stack_trace_is_hostile_should_show_no_link_and_open_nothing() {
    // Arrange
    let tests = sample_tests();
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let _window = shell.open_window();
    let outside = if cfg!(windows) { "C:/Windows/win.ini" } else { "/etc/passwd" };
    let traces = [
        "   at Shop.Cart.Add()\n".repeat(50_000),
        format!("   at Shop.Cart.Add() in {}:line 14", "x".repeat(100_000)),
        format!("   at Shop.Cart.Add() in {outside}:line 1"),
        format!("   at Shop.Cart.Add() in {outside}/../../../../{outside}:line 1"),
        format!("   at Shop.Cart.Add() in {outside}:line 4294967296"),
        format!("   at Shop.Cart.Add() in \u{0}{outside}\u{0}:line \u{202e}1"),
        format!("\u{202e}   at Shop.Cart.Add() in {outside}:line 1\u{2028}   at Shop.Cart.Add() in {outside}:line 2"),
        "   at ".to_owned() + &"(".repeat(5_000) + &")".repeat(5_000),
        "   at Shop.Cart.Add() in :line 1\n   at Shop.Cart.Add() in ::::line 1\n   at  () in :line".to_owned(),
        "\n\n\r\n\n".to_owned(),
    ];

    for trace in traces {
        // Act
        shell.report(vec![TestReport { stack_trace: Some(trace.clone()), ..report_of(&tests, "Counts(points: 2)", TestState::Failed, 1, None) }]);
        shell.select("Counts(points: 2)", "only");
        let details = shell.window_state("details");
        let lines = details.get("stackTraceLines").and_then(Value::as_array).cloned();
        let opened = shell.run("test.go-to-stack-entry", &[("entry", "0")]);

        // Assert
        let start: String = trace.chars().take(40).collect();
        assert!(lines.is_some(), "the details list no lines for {start:?}");
        let lines = lines.unwrap_or_default();
        assert!(lines.len() <= 4_096, "{} lines are shown of {start:?}", lines.len());
        assert!(lines.iter().all(|line| line.get("isLink") == Some(&json!(false))), "a line of {start:?} is a link");
        assert!(matches!(&opened, CommandOutcome::Failed { message } if !message.is_empty()), "{start:?}: {opened:?}");
    }
    assert_eq!(shell.active_document(), None);
}

/// Covers TESTEXP-052 and AGENTS.md rule 30: an `entry` that is no place of a line fails with a sentence and opens nothing, although a line could be opened.
#[test]
fn go_to_stack_entry_when_the_entry_is_hostile_should_fail_and_open_nothing() {
    // Arrange
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let file = SampleSolutionLoad::new().project_file("Sample.Library", "Services/OrderService.cs");
    let trace = format!("   at Sample.Library.Services.OrderService.Total() in {}:line 14", file.display());
    shell.report(vec![TestReport { stack_trace: Some(trace), ..report_of(&tests, "Counts(points: 2)", TestState::Failed, 1, None) }]);
    shell.select("Counts(points: 2)", "only");
    let huge = "9".repeat(10_000);
    let entries = ["18446744073709551616", huge.as_str(), " 0", "0 ", "0x0", "0.0", "1e0", "\u{ff10}", "0\u{0}", "0\n1", "../0", "zero"];

    for entry in entries {
        // Act
        let outcome = shell.run("test.go-to-stack-entry", &[("entry", entry)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{entry:?}: {outcome:?}");
    }
    assert_eq!(shell.active_document(), None);
    assert_eq!(shell.run("test.go-to-stack-entry", &[("entry", "0")]), CommandOutcome::Completed, "the line can be opened");
}
