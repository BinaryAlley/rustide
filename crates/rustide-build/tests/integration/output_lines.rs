//! Integration tests for what a build tells the Output window about its lines: their kinds, and the message the status bar shows (OUTCOLOR-003, OUTPUT-050).

use std::fs;

use rustide_commands::CommandArguments;
use rustide_host_protocol::{BuildOutcome, BuildSeverity, ProjectBuildOutcome, SkipReason};
use serde_json::Value;

use crate::build_shell::{BuildShell, CANCEL, plain, report};

/// Returns the kind and its source of every line of the output, with the text it begins with.
fn kinds(shell: &BuildShell) -> Vec<(String, Option<String>, Option<String>)> {
    let state = shell.state("output.text");
    let lines = state.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
    let field = |line: &Value, name: &str| line.get(name).and_then(Value::as_str).map(str::to_owned);
    lines.iter().map(|line| (field(line, "text").unwrap_or_default(), field(line, "kind"), field(line, "kindSource"))).collect()
}

/// Returns the kind of the last line of the output.
fn last_kind(shell: &BuildShell) -> Option<String> {
    kinds(shell).pop().and_then(|(_, kind, _)| kind)
}

/// Covers OUTCOLOR-002 and OUTCOLOR-003: the lines of our own and the messages of the tools have their kind from data, and everything else has none.
#[test]
fn output_when_a_build_runs_should_know_the_kind_of_its_lines_from_data() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    let failed_path = build.project(1, "Shop.Core").path;

    // Act
    build.send_started(3).expect("the engine reads");
    build.send_project_started(1, "Shop.Core").expect("the engine reads");
    let outputs = vec![
        report(Some(1), BuildSeverity::Error, "broken", Some("/shop/a.cs")),
        report(Some(1), BuildSeverity::Warning, "careful", None),
        report(Some(1), BuildSeverity::Message, "by the way", None),
        plain(Some(1), "0 errors, === 3 failed ==="),
    ];
    build.send_outputs(0, outputs).expect("the engine reads");
    build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Failed).expect("the engine reads");
    let dependency = SkipReason::DependencyFailed { project_path: failed_path };
    build.send_project_finished(2, "Shop.Web", ProjectBuildOutcome::Skipped { reason: dependency }).expect("the engine reads");
    build.send_project_finished(3, "Shop.Tests", ProjectBuildOutcome::UpToDate).expect("the engine reads");
    build.send_outputs(12, vec![plain(None, "after a gap")]).expect("the engine reads");
    build.send_response(BuildOutcome::Failed, [0, 1, 1, 1]).expect("the engine reads");

    // Assert
    assert_eq!(shell.wait_for_end(), "failed");
    let lines = kinds(&shell);
    let expected = [
        ("buildMessage", true),
        ("buildMessage", true),
        ("error", true),
        ("warning", true),
        ("information", true),
        ("buildText", false),
        ("buildMessage", true),
        ("buildMessage", true),
        ("warning", true),
        ("buildText", false),
        ("error", true),
    ];
    let found: Vec<(&str, bool)> = lines.iter().map(|(_, kind, source)| (kind.as_deref().unwrap_or_default(), source.as_deref() == Some("data"))).collect();
    assert_eq!(found, expected, "lines: {lines:#?}");
}

/// Covers OUTCOLOR-003: the last line of a build is a Build Message, an error or a warning, depending on how the build ended.
#[test]
fn output_when_a_build_has_ended_should_give_its_last_line_the_kind_of_its_result() {
    for (outcome, expected_state, expected_kind) in
        [(BuildOutcome::Succeeded, "succeeded", "buildMessage"), (BuildOutcome::Failed, "failed", "error"), (BuildOutcome::Cancelled, "cancelled", "warning")]
    {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let mut build = shell.start_build().expect("the build starts");
        build.send_started(1).expect("the engine reads");
        if expected_state == "cancelled" {
            shell.run(CANCEL);
        }

        // Act
        build.send_response(outcome, [1, 0, 0, 0]).expect("the engine reads");

        // Assert
        assert_eq!(shell.wait_for_end(), expected_state);
        assert_eq!(last_kind(&shell).as_deref(), Some(expected_kind), "the build {expected_state}");
    }
}

/// Covers OUTPUT-050: after going to a message, the status bar shows it without its place: the severity, the code if it has one, and what it says, all known
/// from data.
#[test]
fn go_to_message_when_a_diagnostic_is_opened_should_show_it_in_the_status_bar_without_its_place() {
    let cases = [
        (BuildSeverity::Error, Some("CS0103"), "error CS0103: The name 'shop' is gone"),
        (BuildSeverity::Warning, Some("CS0103"), "warning CS0103: The name 'shop' is gone"),
        (BuildSeverity::Error, None, "error: The name 'shop' is gone"),
        (BuildSeverity::Warning, None, "warning: The name 'shop' is gone"),
    ];
    for (severity, code, expected) in cases {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let file = shell.path_of("Customer.cs");
        fs::write(&file, "one\ntwo\nthree\n").expect("the file can be written");
        let mut build = shell.start_build().expect("the build starts");
        build.send_started(1).expect("the engine reads");
        let mut reported = report(None, severity, "The name 'shop' is gone", Some(&file.to_string_lossy()));
        if let Some(diagnostic) = &mut reported.diagnostic {
            diagnostic.code = code.map(str::to_owned);
        }
        build.send_outputs(0, vec![reported]).expect("the engine reads");
        build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");
        assert_eq!(shell.wait_for_end(), "failed");

        // Act
        shell.run_with("output.go-to-message", &CommandArguments::default().with("line", "1"));

        // Assert
        assert_eq!(shell.status_bar(), expected);
    }
}
