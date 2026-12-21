//! Integration tests for the Git Changes window's filter focus, tab order and state coherence (specs/git/git-changes.md, GITCHANGES-053,
//! GITCHANGES-073, GITCHANGES-082, GITCHANGES-091).

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_git::{CHANGES_FILTER_SHOWN, OngoingOperation, OngoingOperationKind, OperationStep, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StateRegistry};
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, MESSAGE_BOX, modified, snapshot_of, staged},
    git_shell::work_folder,
};

/// Covers GITCHANGES-082 and GITCHANGES-091: once the focus leaves the filter box, the state no longer names a focused filter section.
#[test]
fn filter_when_the_focus_moves_to_a_tree_should_report_no_focused_section() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![staged("one.txt"), modified("two.txt")]).expect("the window opens");
    changes.click("git-section-staged-menu-button");
    changes.click("menu-0-row-4");
    let opened = changes.field("/filter/focusedSection").unwrap_or_default();
    let row = changes.index_of("staged", "one.txt").expect("the staged file has a row");

    // Act
    changes.click_row("staged", row);
    let after = changes.field("/filter/focusedSection").unwrap_or_else(|| Value::from("missing"));

    // Assert
    assert_eq!(opened, json!("staged"), "the box of the section whose menu was used had the focus");
    assert_eq!(after, Value::Null, "the focus is in the tree, so no filter box has it");
}

/// Covers GITCHANGES-053 and GITCHANGES-082: Tab reaches the filter boxes too, in the order of the sections from top to bottom.
#[test]
fn tab_when_the_filter_is_shown_should_reach_the_filter_boxes_in_section_order() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![staged("one.txt"), modified("two.txt")]).expect("the window opens");
    changes.git.shell.context.update(|app| SettingsRegistry::set(app, &CHANGES_FILTER_SHOWN, true));
    changes.git.shell.context.run_until_parked();
    changes.show();
    let mut reached: Vec<String> = Vec::new();

    // Act
    for _ in 0..12 {
        changes.press("tab");
        if let Some(section) = changes.field("/filter/focusedSection").and_then(|value| value.as_str().map(str::to_owned))
            && !reached.contains(&section)
        {
            reached.push(section);
        }
    }

    // Assert
    assert_eq!(reached, ["staged", "changes"], "the boxes are reached from top to bottom: {reached:?}");
}

/// Covers GITCHANGES-053 and GITCHANGES-073: Tab skips the Amend check box while a merge is in progress, where it is hidden.
#[test]
fn tab_when_amend_is_hidden_should_go_from_the_commit_button_to_the_tree() {
    // Arrange
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        ongoing_operation: Override::Fixed(Some(OngoingOperation {
            kind: OngoingOperationKind::Merge,
            step: None::<OperationStep>,
            current: "main".to_owned(),
            incoming: "feature".to_owned(),
        })),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    changes.click(MESSAGE_BOX);

    // Act
    changes.press("tab tab tab home");
    let selected = changes.selected("changes");

    // Assert
    assert_eq!(
        selected.len(),
        1,
        "three tabs from the message box reach the changes tree, past the commit button and Abort, whose Home selects a row: {selected:?}"
    );
}

/// Covers GITCHANGES-081 and GITCHANGES-091: after the list view is switched on, the state already lists flat rows even before the window draws the derived
/// tree.
#[test]
fn state_when_the_list_view_is_switched_on_should_show_list_rows_at_once() {
    // Arrange
    let changes = ChangesWindow::with_files(vec![modified("a.txt"), modified("b.txt")]).expect("the window opens");

    // Act
    let state = changes.git.shell.context.update(|app| {
        let outcome = CommandDispatcher::run(CommandId::new("git.toggle-changes-list-view"), &CommandArguments::default(), app);
        assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
        StateRegistry::read(app, "git.changes").unwrap_or_default()
    });
    let view = state.get("view").cloned();
    let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let kinds: Vec<&str> = rows.iter().filter_map(|row| row.get("kind")?.as_str()).collect();
    let names: Vec<&str> = rows.iter().filter_map(|row| row.get("name")?.as_str()).collect();

    // Assert
    assert_eq!(view, Some(json!("list")), "{state}");
    assert_eq!(kinds, ["file", "file"], "the rows of the list view have no repository or folder row: {rows:?}");
    assert_eq!(names, ["a.txt", "b.txt"], "the rows are the files sorted by path: {rows:?}");
}
