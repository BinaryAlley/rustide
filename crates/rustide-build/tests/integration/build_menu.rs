//! Behavior tests for the Build menu (specs/build/building.md, BUILD-001 to BUILD-005 as far as they belong to stages 1 and 2), read as automation reads it.
//! Which project its rows name is tested in `building_projects.rs`.

use std::path::Path;

use rustide_commands::{CommandId, CommandOutcome, shortcut_keystrokes};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::build_shell::{BUILD_SOLUTION, BuildShell, CANCEL};

/// What a row is expected to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// A row that runs the command with this identifier: its label, shortcut and icon.
    Runs(&'static str, &'static str, Option<&'static str>, Option<&'static str>),
    /// A red row that runs the command with this identifier, which does nothing yet: its label, shortcut and icon.
    Red(&'static str, &'static str, Option<&'static str>, Option<&'static str>),
    /// A separator line.
    Line,
}

/// The rows while no build runs and no project is selected (BUILD-001, and BUILD-003 for what the project rows read then, without Pack).
const ROWS: [Row; 12] = [
    Row::Runs(BUILD_SOLUTION, "Build Solution", Some("F6"), Some("build")),
    Row::Runs("build.rebuild-solution", "Rebuild Solution", None, None),
    Row::Runs("build.clean-solution", "Clean Solution", None, None),
    Row::Red("build.run-code-analysis", "Run Code Analysis on Solution", Some("Alt+F11"), None),
    Row::Line,
    Row::Runs("build.build-project", "Build Selection", Some("Shift+F6"), Some("build")),
    Row::Runs("build.rebuild-project", "Rebuild Selection", None, None),
    Row::Runs("build.clean-project", "Clean Selection", None, None),
    Row::Red("build.publish", "Publish Selection", None, Some("publish")),
    Row::Line,
    Row::Red("build.batch-build", "Batch Build...", None, None),
    Row::Runs("build.configuration-manager", "Configuration Manager...", None, None),
];

/// The rows that a running build adds at the end.
const ROWS_OF_A_RUNNING_BUILD: [Row; 2] = [Row::Line, Row::Runs(CANCEL, "Cancel", Some("Ctrl+Break"), Some("cancel-build"))];

/// Every row that needs no more than an open solution and no running build, which are all of them but Cancel and those of a project.
const ROWS_OF_THE_SOLUTION: [&str; 7] = [
    BUILD_SOLUTION,
    "build.rebuild-solution",
    "build.clean-solution",
    "build.run-code-analysis",
    "build.publish",
    "build.batch-build",
    "build.configuration-manager",
];

/// The rows that need a project beside that, of which none is selected here.
const ROWS_OF_A_PROJECT: [&str; 3] = ["build.build-project", "build.rebuild-project", "build.clean-project"];

/// Returns the Build menu, as the state `shell.menus` lists it.
fn build_menu(shell: &BuildShell) -> Value {
    let menus = shell.state("shell.menus");
    menus.as_array().and_then(|all| all.iter().find(|menu| menu.get("label") == Some(&json!("Build")))).cloned().unwrap_or_default()
}

/// Returns the rows of the Build menu.
fn rows(shell: &BuildShell) -> Vec<Value> {
    build_menu(shell).get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns whether the row that runs `command` is enabled, or `None` when there is no such row or the command itself does not agree.
fn is_enabled(shell: &BuildShell, command: &'static str) -> Option<bool> {
    let row = rows(shell).into_iter().find(|row| row.get("command") == Some(&json!(command)))?;
    row.get("isEnabled")?.as_bool().filter(|is_row_enabled| *is_row_enabled == shell.is_enabled(command))
}

/// Returns the icon of the command that `row` runs.
fn icon_of(shell: &BuildShell, row: &Value) -> Option<&'static str> {
    let commands = shell.context.read(CommandDispatcher::commands);
    commands.into_iter().find(|command| row.get("command") == Some(&json!(command.id.as_str()))).and_then(|command| command.icon)
}

/// Returns whether `row` is what `expected` says.
fn is_as_expected(shell: &BuildShell, row: &Value, expected: Row) -> bool {
    let shown = ["kind", "command", "label", "shortcut", "isImplemented"].map(|name| row.get(name).cloned().unwrap_or_default());
    let (command, label, shortcut, icon, is_implemented) = match expected {
        Row::Line => return *row == json!({ "kind": "separator" }),
        Row::Runs(command, label, shortcut, icon) => (command, label, shortcut, icon, true),
        Row::Red(command, label, shortcut, icon) => (command, label, shortcut, icon, false),
    };
    shown == [json!("command"), json!(command), json!(label), json!(shortcut), json!(is_implemented)] && icon_of(shell, row) == icon
}

/// Returns how the rows of the Build menu differ from `expected`, one line for each difference.
fn differences(shell: &BuildShell, expected: &[Row]) -> Vec<String> {
    let rows = rows(shell);
    let wrong = rows.iter().zip(expected).enumerate().filter(|(_, (row, expected_row))| !is_as_expected(shell, row, **expected_row));
    let count = (rows.len() != expected.len()).then(|| format!("there are {} rows, not {}", rows.len(), expected.len()));
    wrong.map(|(index, (row, expected_row))| format!("row {index}: {row} is not {expected_row:?}")).chain(count).collect()
}

/// Covers BUILD-001, BUILD-003, BUILDBASE-040, NOTDONE-001 and NOTDONE-002: every row is there from the first moment, in order, those without a command behind
/// them in red, and the title is not red, because a row works. No row is Cancel while no build runs.
#[test]
fn build_menu_when_no_build_runs_should_list_every_row_in_order() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    // Act
    let differences = differences(&shell, &ROWS);

    // Assert
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(build_menu(&shell).get("isImplemented"), Some(&json!(true)));
}

/// Covers BUILD-001 and BUILD-004: Cancel and the separator before it are there only while a build runs, also while it is being cancelled, when the row is
/// disabled.
#[test]
fn build_menu_when_a_build_runs_should_list_cancel_until_it_has_ended() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let with_cancel = [ROWS.as_slice(), &ROWS_OF_A_RUNNING_BUILD].concat();
    let mut build = shell.start_build().expect("the build starts");

    // Act
    let while_running = (differences(&shell, &with_cancel), is_enabled(&shell, CANCEL));
    shell.run(CANCEL);
    let while_cancelling = (differences(&shell, &with_cancel), is_enabled(&shell, CANCEL));
    build.send_response(BuildOutcome::Cancelled, [0; 4]).expect("the engine reads");
    shell.wait_for_end();
    let afterwards = differences(&shell, &ROWS);

    // Assert
    assert_eq!(while_running, (Vec::new(), Some(true)));
    assert_eq!(while_cancelling, (Vec::new(), Some(false)));
    assert_eq!(afterwards, Vec::<String>::new());
}

/// Covers BUILD-004 and BUILD-030: every row but Cancel and those of a project is enabled while a solution is open and no build runs. That goes for the red
/// rows too, so that choosing one says that it is not available yet. The rows of a project are disabled as long as no project is selected (BUILD-003).
#[test]
fn build_menu_when_the_solution_or_the_build_changes_should_enable_the_rows_that_can_run() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    shell.close_solution();
    let enabled = || {
        assert_eq!(ROWS_OF_A_PROJECT.map(|command| is_enabled(&shell, command)), [Some(false); 3], "no project is selected");
        ROWS_OF_THE_SOLUTION.map(|command| (command, is_enabled(&shell, command)))
    };
    let all = |is_on: bool| ROWS_OF_THE_SOLUTION.map(|command| (command, Some(is_on)));

    // Act
    let without_solution = enabled();
    shell.open_solution().expect("the solution can be opened");
    let with_solution = enabled();
    let mut build = shell.start_build().expect("the build starts");
    let while_running = enabled();
    shell.run(CANCEL);
    let while_cancelling = enabled();
    build.send_response(BuildOutcome::Cancelled, [0; 4]).expect("the engine reads");
    shell.wait_for_end();
    let afterwards = enabled();

    // Assert
    assert_eq!(without_solution, all(false), "without a solution");
    assert_eq!(with_solution, all(true), "with a solution");
    assert_eq!(while_running, all(false), "while a build runs");
    assert_eq!(while_cancelling, all(false), "while a build is being cancelled");
    assert_eq!(afterwards, all(true), "after a build");
}

/// Covers AGENTS.md rule 30 and BUILD-002: a row of a later stage says that it does nothing yet, and its keys can be pressed.
#[test]
fn run_when_the_command_belongs_to_a_later_stage_should_say_that_it_is_not_implemented() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    for row in ROWS {
        let Row::Red(id, label, shortcut, _) = row else { continue };

        // Act
        let outcome = shell.run(id);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{id}: {outcome:?}");
        assert!(shell.status_bar().starts_with(label.trim_end_matches("...")), "{id}: {}", shell.status_bar());
        assert!(shortcut.is_none_or(|text| shortcut_keystrokes(text).is_some()), "{id}: {shortcut:?} is bound to no key");
    }
}

/// Covers BUILD-001 and AGENTS.md rule 16: the icons of the rows are drawn by us, and Cancel does not look like Build.
#[test]
fn build_menu_when_a_row_has_an_icon_should_name_one_that_was_drawn() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");

    for id in [BUILD_SOLUTION, "build.build-project", "build.publish", CANCEL] {
        // Act
        let icon = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).and_then(|command| command.icon);

        // Assert
        assert!(icon.is_some_and(|name| sources.join(format!("{name}.pcraft")).is_file()), "{id}: {icon:?} was not drawn");
        assert_eq!(icon == Some("build"), id == BUILD_SOLUTION || id == "build.build-project", "{id}: {icon:?}");
    }
}
