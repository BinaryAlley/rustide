//! Integration tests for the windows that a run of tests brings to the front (TESTEXP-032 and TESTEXP-037), with the features that build, that show the output
//! and that list the errors as they are in the desktop app.

use rustide_commands::CommandOutcome;
use rustide_user_interface::{DOCK_TOOL_WINDOW, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::test_explorer_shell::{RUN, TestsShell, usual_run};

/// Returns the tab group in `value`, at any depth, that holds the tool window `id`, as the state of the docking lists it.
fn group_with<'value>(value: &'value Value, id: &str) -> Option<&'value Value> {
    let holds_it = |windows: &Value| windows.as_array().is_some_and(|all| all.iter().any(|window| window == id));
    match value {
        Value::Object(fields) if fields.get("windows").is_some_and(holds_it) => Some(value),
        Value::Object(fields) => fields.values().find_map(|field| group_with(field, id)),
        Value::Array(items) => items.iter().find_map(|item| group_with(item, id)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
    }
}

/// Puts the Test Explorer into the tab group of the Output window and the Error List, in front of them and with the focus, and returns what the commands for
/// that did.
fn put_in_one_group(shell: &TestsShell) -> [CommandOutcome; 3] {
    let shown = shell.run("view.output", &[]);
    let docking = shell.state("shell.docking");
    let group = group_with(&docking, "output").and_then(|found| found.get("id")).map_or_default(Value::to_string);
    let docked = shell.run(DOCK_TOOL_WINDOW.as_str(), &[("toolWindow", "test-explorer"), ("target", &format!("group:{group}:center"))]);
    [shown, docked, shell.run("view.test-explorer", &[])]
}

/// Returns the window in front of the group of the Output window, the tool window in use and the output that is chosen.
fn front_use_and_output(shell: &TestsShell) -> [Value; 3] {
    let docking = shell.state("shell.docking");
    let in_front = group_with(&docking, "output").and_then(|group| group.get("shownWindow"));
    [in_front.cloned(), docking.get("active").cloned(), shell.state("output.text").get("selected").cloned()].map(Option::unwrap_or_default)
}

/// Covers TESTEXP-032 and TESTEXP-037 in the main window, with the Test Explorer, the Output window and the Error List in one tab group: the Test Explorer
/// stays in front of a run that builds, and the build's output is the chosen one then. After a build that failed the Error List is in front, with the focus
/// when a person ran the tests, and behind the Test Explorer when an agent did.
#[test]
fn run_all_when_it_builds_should_leave_the_test_explorer_in_front_unless_the_build_fails() {
    let run_programs: &[&'static str] = &[RUN_PROGRAMS.name];
    let cases = [
        ("a person, and the build succeeds", None, false, "test-explorer"),
        ("a person, and the build fails", None, true, "error-list"),
        ("an agent, and the build succeeds", Some(run_programs), false, "test-explorer"),
        ("an agent, and the build fails", Some(run_programs), true, "test-explorer"),
    ];
    for (case, permissions, fails, in_front_at_the_end) in cases {
        // Arrange
        let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
        let window = shell.open_window().expect("the main window opens");
        let arranged = put_in_one_group(&shell);
        if fails {
            shell.host.fail_builds().expect("this can be noted");
        }
        if let Some(names) = permissions {
            shell.switch_on(names);
        }
        let [front_before, in_use_before, _] = front_use_and_output(&shell);

        // Act
        let outcome = permissions.map_or_else(|| shell.run("test.run-all", &[]), |names| shell.run_as_agent(names, "test.run-all", &[]));
        let is_in_the_way = |waiting: &TestsShell| front_use_and_output(waiting).first() == Some(&json!("output"));
        let was_covered_at_first = is_in_the_way(&shell);
        let has_ended_or_is_covered = shell.wait_until(|waiting| waiting.is_running() == Some(false) || is_in_the_way(waiting));
        window.run_until_parked();

        // Assert
        assert!(arranged.iter().all(|done| *done == CommandOutcome::Completed), "{case}: {arranged:?}");
        assert_eq!([front_before, in_use_before], [json!("test-explorer"), json!("test-explorer")], "{case}");
        assert!(matches!(outcome, CommandOutcome::Started { .. }) && has_ended_or_is_covered, "{case}: {outcome:?}, {}", shell.state(RUN));
        assert!(!was_covered_at_first && !is_in_the_way(&shell), "{case}: the Output window came to the front");
        assert_eq!(front_use_and_output(&shell), [json!(in_front_at_the_end), json!(in_front_at_the_end), json!("Build")], "{case}");
        let ending = shell.state(RUN).pointer("/last/ending").cloned();
        assert_eq!(ending, Some(json!(if fails { "buildFailed" } else { "finished" })), "{case}");
    }
}
