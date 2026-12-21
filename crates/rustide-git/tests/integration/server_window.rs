//! Integration tests for what the Git Changes window and the status bar show of the server operations and conflicts of stage 4
//! (specs/git/fetch-pull-push.md, specs/git/conflicts.md, specs/git/status-bar.md).

use gpui::{Modifiers, VisualTestContext, px};
use rustide_commands::CommandOutcome;
use rustide_git::{GitOperation, OngoingOperation, OngoingOperationKind, OperationProgress, OperationStep, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::Override;
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, in_conflict, snapshot_of, snapshot_with, staged},
    git_shell::GitShell,
    git_window::GitWindow,
};

/// Returns the window of the dialog beside the main window `git`, once it has drawn.
fn dialog_window(git: &mut GitWindow) -> Option<VisualTestContext> {
    let main = git.window.update(|window, _| window.window_handle());
    let handle = git.shell.context.windows().into_iter().find(|handle| *handle != main)?;
    let dialog = VisualTestContext::from_window(handle, &git.shell.context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Clicks the middle of the element `selector` of `window`.
fn click(window: &mut VisualTestContext, selector: &'static str) -> bool {
    let Some(bounds) = window.debug_bounds(selector) else { return false };
    window.simulate_click(bounds.center(), Modifiers::none());
    window.run_until_parked();
    true
}

/// Returns the commands of the buttons in the toolbar of `changes`.
fn toolbar_commands(changes: &ChangesWindow) -> Vec<String> {
    changes
        .field("/toolbar")
        .and_then(|toolbar| toolbar.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|button| button.get("command").and_then(|command| command.as_str()).map(str::to_owned))
        .collect()
}

/// Returns the rows of the submenu with `label` in `rows`.
fn submenu_rows<'value>(rows: &'value [Value], label: &str) -> &'value [Value] {
    rows.iter()
        .find(|row| row.get("kind") == Some(&json!("submenu")) && row.get("label") == Some(&json!(label)))
        .and_then(|row| row.get("rows"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Covers GITREMOTE-002 and GITREMOTE-070: hiding a button through git.toggle-toolbar-action takes it out of the toolbar and shows it unticked in
/// Show Toolbar Actions, and toggling it again brings it back.
#[test]
fn toolbar_when_a_button_is_hidden_should_leave_it_out_and_show_it_unticked() {
    // Arrange
    let snapshot = snapshot_of(RepositorySnapshotOverrides { files: Override::Fixed(vec![staged("a.txt")]), ..RepositorySnapshotOverrides::default() });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    let before = toolbar_commands(&changes);

    // Act
    let hidden = changes.run("git.toggle-toolbar-action", &[("action", "fetch")]);
    let while_hidden = toolbar_commands(&changes);
    let toolbar_rows = changes.field("/toolbar/3/dropDown/rows").and_then(|rows| rows.as_array().cloned()).unwrap_or_default();
    let fetch_row = submenu_rows(&toolbar_rows, "Show Toolbar Actions").iter().find(|row| row.get("label") == Some(&json!("Fetch"))).cloned();
    changes.run("git.toggle-toolbar-action", &[("action", "fetch")]);
    let after = toolbar_commands(&changes);

    // Assert
    assert!(matches!(hidden, CommandOutcome::Completed), "{hidden:?}");
    assert_eq!(before, ["git.fetch", "git.pull", "git.push", "git.sync", "git.additional-operations"]);
    assert_eq!(while_hidden, ["git.pull", "git.push", "git.sync", "git.additional-operations"]);
    assert_eq!(fetch_row.and_then(|row| row.get("isChecked").cloned()), Some(json!(false)), "{toolbar_rows:?}");
    assert_eq!(after, before, "toggling again shows the button again");
}

/// Covers GITBASE-031, GITBASE-032 and GITREMOTE-030: while a server operation runs the buttons give way to Cancel, the commit button is disabled,
/// the line under the branch box names the operation with Git's progress, and Cancel stops it.
#[test]
fn toolbar_and_commits_line_when_a_fetch_runs_should_show_progress_and_cancel() {
    // Arrange
    let snapshot = snapshot_of(RepositorySnapshotOverrides { files: Override::Fixed(vec![staged("a.txt")]), ..RepositorySnapshotOverrides::default() });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

    // Act
    let started = changes.run("git.fetch", &[]);
    let operation = changes.git.shell.next_operation().expect("the fetch started");
    let running_toolbar = changes.field("/toolbar").and_then(|toolbar| toolbar.as_array().cloned()).unwrap_or_default();
    let commit_enabled = changes.field("/commitButton/isEnabled");
    let reported = operation.report_progress(OperationProgress { activity: "Fetching from origin".to_owned(), percent: Some(45), is_cancellable: true });
    changes.git.shell.context.run_until_parked();
    let line = changes.text("/commitsLine/text");
    let progress = changes.field("/toolbar/0/text");
    let cancelled = changes.run("git.cancel-operation", &[]);
    let was_cancelled = operation.is_cancelled();
    let _is_sent = operation.end(rustide_git::OperationOutcome::Cancelled);
    let _answered = changes.git.shell.answer_reads(&snapshot_with(vec![staged("a.txt")]));
    let after = toolbar_commands(&changes);

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    let commands: Vec<&str> = running_toolbar.iter().filter_map(|button| button.get("command")?.as_str()).collect();
    assert_eq!(commands, ["git.cancel-operation", "git.additional-operations"]);
    assert_eq!(running_toolbar.first().and_then(|button| button.get("text")), Some(&json!("Cancel")));
    assert_eq!(commit_enabled, Some(json!(false)), "the commit button is disabled while the fetch runs");
    assert!(reported, "the progress was wanted");
    assert_eq!(line, "Fetching from origin: 45%");
    assert_eq!(progress, Some(json!("Cancel")));
    assert!(matches!(cancelled, CommandOutcome::Completed), "{cancelled:?}");
    assert!(was_cancelled, "Cancel asks the operation to stop");
    assert_eq!(after, ["git.fetch", "git.pull", "git.push", "git.sync", "git.additional-operations"]);
}

/// Covers GITREMOTE-010 and GITREMOTE-020: when a remote operation is disabled, its submenu still opens with its remotes disabled, and Open in
/// Browser is left out when the remote has no web page.
#[test]
fn toolbar_menu_when_an_operation_is_disabled_or_there_is_no_page_should_disable_or_hide_rows() {
    // Arrange
    let merge = OngoingOperation { kind: OngoingOperationKind::Merge, step: None, current: "main".to_owned(), incoming: "topic".to_owned() };
    let merging = snapshot_of(RepositorySnapshotOverrides { ongoing_operation: Override::Fixed(Some(merge)), ..RepositorySnapshotOverrides::default() });
    let changes = ChangesWindow::with_snapshot(&merging).expect("the window opens");
    let rows = changes.field("/toolbar/4/dropDown/rows").and_then(|rows| rows.as_array().cloned()).unwrap_or_default();
    let fetch_rows = submenu_rows(&rows, "Fetch from");
    let without_page = snapshot_of(RepositorySnapshotOverrides { remotes: Override::Fixed(Vec::new()), ..RepositorySnapshotOverrides::default() });
    let no_page = ChangesWindow::with_snapshot(&without_page).expect("the window opens");
    let no_page_rows = no_page.field("/toolbar/4/dropDown/rows").and_then(|no_page_list| no_page_list.as_array().cloned()).unwrap_or_default();

    // Assert
    assert_eq!(fetch_rows.len(), 1, "the remote is listed: {rows:?}");
    assert_eq!(fetch_rows.first().and_then(|row| row.get("label")), Some(&json!("origin")));
    assert_eq!(fetch_rows.first().and_then(|row| row.get("isEnabled")), Some(&json!(false)), "the disabled Fetch disables its remote");
    assert!(!no_page_rows.iter().any(|row| row.get("label") == Some(&json!("Open in Browser"))), "no page, no row: {no_page_rows:?}");
}

/// Covers GITCONFLICT-003: in a rebase with conflicts Continue is disabled and Skip and Abort stand beside it, drawn instead of Commit and Amend.
#[test]
fn rebase_when_conflicts_remain_should_disable_continue_and_draw_skip_and_abort() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(rebase)),
        files: Override::Fixed(vec![in_conflict("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

    // Act
    changes.show();
    let buttons = changes.field("/operationButtons").and_then(|buttons| buttons.as_array().cloned()).unwrap_or_default();
    let drawn = ["git-continue-button", "git-skip-button", "git-abort-button"].map(|selector| changes.is_drawn(selector));
    let amend_drawn = changes.is_drawn("git-amend");

    // Assert
    let state: Vec<(Option<&str>, Option<bool>)> =
        buttons.iter().map(|button| (button.get("command").and_then(Value::as_str), button.get("isEnabled").and_then(Value::as_bool))).collect();
    assert_eq!(state, [(Some("git.continue-operation"), Some(false)), (Some("git.skip-commit"), Some(true)), (Some("git.abort-operation"), Some(true)),]);
    assert_eq!(drawn, [true; 3]);
    assert!(!amend_drawn, "Abort takes the place of Amend");
    assert_eq!(changes.field("/commitButton/isEnabled"), Some(json!(false)), "Continue is the Commit button's place");
}

/// Covers GITREMOTE-060 and GITREMOTE-070: the Manage Remotes dialog opens in a window of its own, lists the remotes, lets Add fill the three fields
/// and hands the remote to Git, and closes through its close button.
#[test]
fn manage_remotes_when_opened_should_list_the_remotes_and_add_one() {
    // Arrange
    let snapshot = snapshot_with(Vec::new());
    let mut git = GitWindow::new(GitShell::with_snapshot(&snapshot).expect("the repository is read")).expect("the window opens");
    git.shell.run("git.manage-remotes", &[]);
    git.shell.context.run_until_parked();

    // Act
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    let title = dialog.window_title();
    let list_shown = ["remotes-list", "remotes-row-origin", "remotes-add-button", "remotes-remove-button", "remotes-edit-button", "remotes-repository-path"]
        .map(|selector| dialog.debug_bounds(selector).is_some());
    let clicked_add = click(&mut dialog, "remotes-add-button");
    let form_shown = ["remote-name-box", "remote-fetch-box", "remote-push-box", "remotes-save-button", "remotes-cancel-button"]
        .map(|selector| dialog.debug_bounds(selector).is_some());
    dialog.simulate_input("backup");
    dialog.simulate_keystrokes("tab");
    dialog.simulate_input("https://example.invalid/backup.git");
    dialog.simulate_keystrokes("tab");
    dialog.simulate_input("https://example.invalid/push.git");
    let clicked_save = click(&mut dialog, "remotes-save-button");
    let operation = git.shell.next_operation().map(|operation| operation.operation().clone());
    let list_again = dialog.debug_bounds("remotes-list").is_some();
    let closed = click(&mut dialog, "dialog-close");
    git.shell.context.run_until_parked();

    // Assert
    assert_eq!(title.as_deref(), Some("Manage Remotes"));
    assert_eq!(list_shown, [true; 6], "the list shows the remote and its buttons");
    assert!(clicked_add && form_shown == [true; 5], "Add opens the form with three fields");
    assert!(clicked_save && list_again, "saving goes back to the list");
    assert_eq!(
        operation,
        Some(GitOperation::AddRemote {
            name: "backup".to_owned(),
            fetch_address: "https://example.invalid/backup.git".to_owned(),
            push_address: Some("https://example.invalid/push.git".to_owned()),
        })
    );
    assert!(closed, "the close button closes the dialog");
    assert_eq!(
        git.shell.context.read(|app| rustide_user_interface::StateRegistry::read(app, "git.remotes")).and_then(|state| state.get("isDialogOpen").cloned()),
        Some(json!(false))
    );
}

/// Covers GITBAR-012: clicking the outgoing and incoming commits opens its menu above the bar, with View All Commits and the server commands.
#[test]
fn status_bar_when_commits_are_clicked_should_open_their_menu_above_the_bar() {
    // Arrange
    let snapshot = snapshot_with(Vec::new());
    let mut git = GitWindow::with_snapshot(&snapshot).expect("the window opens");
    let item = git.bounds("git.commits-status-bar-item").expect("the commits are drawn");

    // Act
    let clicked = git.click("git.commits-status-bar-item");
    let menu = git.bounds("menu-0");
    let state = git.state("shell.status-bar");
    let item_state =
        state.get("items").and_then(Value::as_array).and_then(|items| items.iter().find(|status_item| status_item.get("id") == Some(&json!("git.commits"))));
    let rows = item_state.and_then(|commit_item| commit_item.get("menu")).and_then(Value::as_array).cloned().unwrap_or_default();

    // Assert
    assert!(clicked);
    let menu = menu.expect("the menu opens");
    assert!(menu.bottom() <= item.top() + px(1.0), "the menu stands above the bar: {menu:?}, {item:?}");
    let shown: Vec<(&str, &str)> = rows.iter().filter_map(|row| Some((row.get("command")?.as_str()?, row.get("label")?.as_str()?))).collect();
    assert_eq!(
        shown,
        [
            ("view.git-repository", "View All Commits"),
            ("git.fetch", "Fetch"),
            ("git.pull", "Pull"),
            ("git.push", "Push"),
            ("git.sync", "Sync (Pull then Push)"),
        ]
    );
    let commits = rows.first().cloned().unwrap_or_default();
    assert_eq!(commits.get("isImplemented"), Some(&json!(false)), "View All Commits belongs to stage 6");
}
