//! Behavior tests for the Git menu (specs/git/git-menu.md), read as automation reads it through `shell.menus` and the command registry.

use std::{path::PathBuf, rc::Rc, sync::Arc};

use gpui::{App, AppContext as _, TestAppContext};
use rustide_commands::{AgentAccess, Command, CommandAvailability, CommandId, CommandOutcome, PermissionNeed};
use rustide_git::{
    COMMIT, GitMessage, GitService, GitServiceOptions, GitVersion, RepositoryReading, RepositorySnapshot,
    fixtures::{FakeOperationRunner, FakeRepositoryReader, RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_platform::FolderWatch;
use rustide_testkit::Override;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, DocumentWell, PUSH, RUN_PROGRAMS, SolutionService, StateRegistry, StatusMessage, main_menus, register_shell_commands,
    register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::git_shell::{GitShell, work_folder};

/// The label of `git.open-in-file-manager` on this system (GITMENU-001, GITREMOTE-022).
const OPEN_IN_FILE_MANAGER_LABEL: &str = if cfg!(windows) { "Open in File Explorer" } else { "Open in File Manager" };

/// The label of `git.open-in-terminal` on this system (GITMENU-001, GITREMOTE-022).
const OPEN_IN_TERMINAL_LABEL: &str = if cfg!(windows) { "Open in Command Prompt" } else { "Open in Terminal" };

/// Why agents cannot open the Options window (OPTIONS-080).
const OPTIONS_WINDOW_REASON: &str = "Only the user can use the Options window.";

/// The commands that need the permission Commit (GITBASE-087).
const NEEDS_COMMIT: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]);

/// The commands that need the permission Push (GITBASE-087).
const NEEDS_PUSH: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&PUSH)]);

/// The commands that need both permissions Commit and Push (GITBASE-087).
const NEEDS_COMMIT_AND_PUSH: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT), PermissionNeed::Always(&PUSH)]);

/// The commands that start a program and so need the permission Run Programs (ADR 0006).
const NEEDS_RUN_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// The commands that only open the Options window, which belongs to the user (OPTIONS-080, OPTIONS-084).
const OPTIONS_WINDOW_ONLY: AgentAccess = AgentAccess::UserOnly { reason: OPTIONS_WINDOW_REASON };

/// Why agents cannot change the remotes of a repository (GITBASE-087).
const REMOTES_USER_ONLY: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can change the remotes of a repository." };

/// Returns whether the command `id` of the Git menu does something now: the rows of stage 4 work, and the folder and terminal work since stage 2.
fn is_implemented_now(id: &str) -> bool {
    matches!(
        id,
        "git.fetch"
            | "git.pull"
            | "git.push"
            | "git.sync"
            | "git.new-branch"
            | "git.manage-remotes"
            | "git.open-in-browser"
            | "git.open-in-file-manager"
            | "git.open-in-terminal"
    )
}

/// One row of the Git menu as the spec describes it. Every command row and submenu row of stage 1 is red (GITMENU-002, NOTDONE-001, NOTDONE-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// A command row: command, label, shortcut, icon and whether it is enabled.
    Command(&'static str, &'static str, Option<&'static str>, Option<&'static str>, bool),
    /// A submenu row with its label.
    Submenu(&'static str),
    /// A separator line.
    Line,
}

/// A command row of the Git menu as the command registry holds it: command, label, shortcut, icon and what agents need.
struct CommandExpectation {
    /// The identifier.
    id: &'static str,
    /// Its label.
    label: &'static str,
    /// Its shortcut, if it has one.
    shortcut: Option<&'static str>,
    /// The name of its icon, if it has one.
    icon: Option<&'static str>,
    /// What agents need to run it.
    access: AgentAccess,
}

/// Every command of the Git menu, with the label, shortcut, icon and agent access that its spec gives it.
const COMMANDS: [CommandExpectation; 15] = [
    CommandExpectation {
        id: "file.clone-repository",
        label: "Clone Repository...",
        shortcut: None,
        icon: Some("clone-repository"),
        access: AgentAccess::UNDECIDED,
    },
    CommandExpectation {
        id: "git.create-repository",
        label: "Create Git Repository...",
        shortcut: None,
        icon: Some("create-repository"),
        access: AgentAccess::UNDECIDED,
    },
    CommandExpectation { id: "git.show-local-repositories", label: "Local Repositories...", shortcut: None, icon: None, access: AgentAccess::Harmless },
    CommandExpectation { id: "git.commit-or-stash", label: "Commit or Stash...", shortcut: None, icon: None, access: AgentAccess::Harmless },
    CommandExpectation { id: "git.fetch", label: "Fetch", shortcut: None, icon: Some("fetch"), access: AgentAccess::Harmless },
    CommandExpectation { id: "git.pull", label: "Pull", shortcut: None, icon: Some("pull"), access: NEEDS_COMMIT },
    CommandExpectation { id: "git.push", label: "Push", shortcut: None, icon: Some("push"), access: NEEDS_PUSH },
    CommandExpectation { id: "git.sync", label: "Sync (Pull then Push)", shortcut: None, icon: Some("sync"), access: NEEDS_COMMIT_AND_PUSH },
    CommandExpectation {
        id: "git.new-branch",
        label: "New Branch...",
        shortcut: None,
        icon: Some("new-branch"),
        access: AgentAccess::DependsOnState {
            explanation: "It needs the permission Discard Unsaved Work when the repository has changes that the checkout could touch.",
        },
    },
    CommandExpectation {
        id: "view.git-repository",
        label: "Git Repository",
        shortcut: Some("Ctrl+0, Ctrl+R"),
        icon: Some("view-history"),
        access: AgentAccess::Harmless,
    },
    CommandExpectation { id: "git.manage-branches", label: "Manage Branches", shortcut: None, icon: Some("manage-branches"), access: AgentAccess::Harmless },
    CommandExpectation {
        id: "git.open-in-file-manager",
        label: OPEN_IN_FILE_MANAGER_LABEL,
        shortcut: None,
        icon: Some("open-file"),
        access: NEEDS_RUN_PROGRAMS,
    },
    CommandExpectation { id: "git.open-in-terminal", label: OPEN_IN_TERMINAL_LABEL, shortcut: None, icon: Some("terminal"), access: NEEDS_RUN_PROGRAMS },
    CommandExpectation { id: "git.manage-remotes", label: "Manage Remotes...", shortcut: None, icon: Some("gear"), access: REMOTES_USER_ONLY },
    CommandExpectation { id: "git.show-settings", label: "Settings", shortcut: None, icon: Some("gear"), access: OPTIONS_WINDOW_ONLY },
];

/// Returns the rows the Git menu lists, with `is_usable_repository` saying whether rows 4 to 14 are enabled and `shows_create_repository` whether row 2 stands
/// in it (GITMENU-001, GITMENU-002).
fn expected_rows(is_usable_repository: bool, shows_create_repository: bool) -> Vec<Row> {
    let is_enabled = is_usable_repository;
    let mut rows = vec![Row::Command("file.clone-repository", "Clone Repository...", None, Some("clone-repository"), true)];
    if shows_create_repository {
        rows.push(Row::Command("git.create-repository", "Create Git Repository...", None, Some("create-repository"), true));
    }
    rows.extend([
        // No repository is known yet, so the feature gives the submenu no rows (NOTDONE-007).
        Row::Submenu("Local Repositories..."),
        Row::Line,
        Row::Command("git.commit-or-stash", "Commit or Stash...", None, None, is_enabled),
        Row::Line,
        Row::Command("git.fetch", "Fetch", None, Some("fetch"), is_enabled),
        Row::Command("git.pull", "Pull", None, Some("pull"), is_enabled),
        Row::Command("git.push", "Push", None, Some("push"), is_enabled),
        Row::Command("git.sync", "Sync (Pull then Push)", None, Some("sync"), is_enabled),
        Row::Line,
        Row::Command("git.new-branch", "New Branch...", None, Some("new-branch"), is_enabled),
        Row::Command("view.git-repository", "View Branch History", Some("Ctrl+0, Ctrl+R"), Some("view-history"), is_enabled),
        Row::Command("git.manage-branches", "Manage Branches", None, Some("manage-branches"), is_usable_repository || shows_create_repository),
        Row::Line,
        Row::Command("git.open-in-file-manager", OPEN_IN_FILE_MANAGER_LABEL, None, Some("open-file"), is_enabled),
        Row::Command("git.open-in-terminal", OPEN_IN_TERMINAL_LABEL, None, Some("terminal"), is_enabled),
        Row::Line,
        Row::Command("git.manage-remotes", "Manage Remotes...", None, Some("gear"), is_enabled),
        Row::Command("git.show-settings", "Settings", None, Some("gear"), true),
    ]);
    rows
}

/// Returns the shell whose Git service is ready, with no solution open and the shell's states registered.
///
/// # Errors
///
/// Returns why the service or the shell states could not be set up.
fn shell_with_states() -> Result<GitShell, String> {
    let shell = GitShell::new().map_err(|error| error.to_string())?;
    shell.context.update(|app| register_shell_states(app, &shell.solution)).map_err(str::to_owned)?;
    Ok(shell)
}

/// Returns a shell with the solution `Shop` open and its repository read as `reading`.
///
/// # Errors
///
/// Returns why the shell could not be set up or the repository could not be read.
fn shell_after(reading: RepositoryReading) -> Result<GitShell, String> {
    let mut shell = shell_with_states()?;
    shell.open_solution(&work_folder());
    shell.answer_next(reading)?;
    Ok(shell)
}

/// Returns a snapshot of the repository `Shop`.
fn snapshot() -> RepositorySnapshot {
    RepositorySnapshotFixture::default()
        .create_with(RepositorySnapshotOverrides { top_folder: Override::Fixed(work_folder()), ..RepositorySnapshotOverrides::default() })
}

/// Returns the Git menu of `app` as the state `shell.menus` lists it.
fn git_menu_in(app: &App) -> Value {
    let menus = StateRegistry::read(app, "shell.menus").unwrap_or_default();
    menus.as_array().and_then(|all| all.iter().find(|menu| menu.get("label") == Some(&json!("Git")))).cloned().unwrap_or_default()
}

/// Returns the Git menu of `shell` as the state `shell.menus` lists it.
fn git_menu(shell: &GitShell) -> Value {
    shell.context.read(git_menu_in)
}

/// Returns the rows of the Git menu of `shell`.
fn rows(shell: &GitShell) -> Vec<Value> {
    git_menu(shell).get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the name of the icon of the command `id`.
fn icon_of(shell: &GitShell, id: &'static str) -> Option<&'static str> {
    shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).and_then(|command| command.icon)
}

/// Returns whether `row` is as `expected` says.
fn is_as_expected(shell: &GitShell, row: &Value, expected: Row) -> bool {
    match expected {
        Row::Line => *row == json!({ "kind": "separator" }),
        Row::Submenu(label) => row == &json!({ "kind": "submenu", "label": label, "isEnabled": false, "isImplemented": true, "rows": [] }),
        Row::Command(id, label, shortcut, icon, is_enabled) => {
            let shown = ["kind", "command", "label", "shortcut", "isEnabled", "isImplemented"].map(|name| row.get(name).cloned().unwrap_or(Value::Null));
            let is_implemented = is_implemented_now(id);
            shown == [json!("command"), json!(id), json!(label), json!(shortcut), json!(is_enabled), json!(is_implemented)] && icon_of(shell, id) == icon
        }
    }
}

/// Returns how the rows of the Git menu of `shell` differ from `expected`, one line for each difference.
fn differences(shell: &GitShell, expected: &[Row]) -> Vec<String> {
    let rows = rows(shell);
    let wrong = rows.iter().zip(expected).enumerate().filter(|(_, (row, expected_row))| !is_as_expected(shell, row, **expected_row));
    let count = (rows.len() != expected.len()).then(|| format!("there are {} rows, not {}", rows.len(), expected.len()));
    wrong.map(|(index, (row, expected_row))| format!("row {index}: {row} is not {expected_row:?}")).chain(count).collect()
}

/// Returns whether the row that runs `command` is enabled, or `None` when there is no such row or the command does not agree.
fn is_enabled(shell: &GitShell, command: &'static str) -> Option<bool> {
    let row = rows(shell).into_iter().find(|row| row.get("command") == Some(&json!(command)))?;
    row.get("isEnabled")?.as_bool().filter(|is_row_enabled| *is_row_enabled == shell.is_enabled(command))
}

/// Covers GITMENU-001, GITMENU-002, GITMENU-005 and NOTDONE-001: with a usable repository the menu lists every row in order, with its label and icon, and every
/// row is red while its command belongs to a later stage.
#[test]
fn git_menu_when_the_repository_is_ready_should_list_every_row_in_order() {
    // Arrange
    let shell = shell_after(RepositoryReading::Ready(Box::new(snapshot()))).expect("the shell can be set up");
    let expected = expected_rows(true, false);

    // Act
    let differences = differences(&shell, &expected);
    let menu = git_menu(&shell);

    // Assert
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(menu.get("isImplemented"), Some(&json!(true)), "the rows that open the folder or a terminal work since stage 2: {menu}");
}

/// Covers GITMENU-001, GITMENU-002 and the edge case of no solution: rows 4 to 14 are enabled while there is a usable repository, and
/// Create Git Repository... stands in the menu only while the solution is in no repository. As in the product, Manage Branches stays enabled for a solution in
/// no repository.
#[test]
fn git_menu_when_the_repository_state_changes_should_show_create_repository_and_enable_the_rows_that_can_run() {
    // Arrange
    let version = GitVersion::parse("git version 2.10.2").expect("it is a version");
    let cases = [
        ("a solution in no repository", RepositoryReading::NoRepository, true, false),
        ("Git is not installed", RepositoryReading::GitNotFound, false, false),
        ("Git is too old", RepositoryReading::GitTooOld { installed: version, needed: GitVersion::MINIMUM }, false, false),
        ("the repository cannot be read", RepositoryReading::Unreadable { message: GitMessage::from_output(b"fatal: no") }, false, false),
        ("a usable repository", RepositoryReading::Ready(Box::new(snapshot())), false, true),
    ];

    for (case, reading, shows_create_repository, is_usable_repository) in cases {
        let shell = shell_after(reading).expect("the shell can be set up");

        // Act
        let differences = differences(&shell, &expected_rows(is_usable_repository, shows_create_repository));

        // Assert
        assert!(differences.is_empty(), "case: {case}: {}", differences.join("\n"));
    }
}

/// Covers GITMENU-002 and the edge case of no solution: with no solution open, and while the repository is still being read, rows 4 to 14 are disabled and the
/// row of Create Git Repository... is hidden. Closing the solution disables them again.
#[test]
fn git_menu_when_no_solution_is_open_or_the_repository_is_still_read_should_disable_rows_4_to_14() {
    // Arrange
    let mut shell = shell_with_states().expect("the shell can be set up");

    // Act
    let without_solution = differences(&shell, &expected_rows(false, false));
    shell.open_solution(&work_folder());
    let while_reading = differences(&shell, &expected_rows(false, false));
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot()))).expect("the repository is read");
    let with_repository = differences(&shell, &expected_rows(true, false));
    shell.close_solution();
    let after_closing = differences(&shell, &expected_rows(false, false));

    // Assert
    for (case, differences) in [
        ("no solution", without_solution),
        ("while reading", while_reading),
        ("a usable repository", with_repository),
        ("after closing the solution", after_closing),
    ] {
        assert!(differences.is_empty(), "case: {case}: {}", differences.join("\n"));
    }
}

/// Covers GITMENU-005 and AGENTS.md rule 30: every command of the menu is registered with the label, shortcut, icon and agent access of its spec; the rows
/// of later stages do nothing yet and say so, and Local Repositories... opens the repository picker.
#[test]
fn git_menu_when_a_row_is_activated_should_report_that_its_command_is_not_implemented() {
    // Arrange
    let mut shell = shell_after(RepositoryReading::Ready(Box::new(snapshot()))).expect("the shell can be set up");

    for expected in &COMMANDS {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(expected.id)));
        let is_implemented = shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(expected.id)));
        let registered = command.expect("the command of the menu is registered");
        assert_eq!((registered.label, registered.shortcut, registered.icon), (expected.label, expected.shortcut, expected.icon), "command: {}", expected.id);
        assert_eq!(registered.agent_access, expected.access, "command: {}", expected.id);
        if is_implemented_now(expected.id) {
            assert_eq!((registered.availability, is_implemented), (CommandAvailability::Available, true), "command: {}", expected.id);
            if expected.id == "git.new-branch" {
                let outcome = shell.run(expected.id, &[]);
                assert_eq!(outcome, CommandOutcome::Completed, "New Branch... opens the dialog");
            }
            continue;
        }
        if expected.id == "git.show-local-repositories" {
            let outcome = shell.run(expected.id, &[]);
            let is_picker_open = shell.context.read(|app| StateRegistry::read(app, "git.repositories")).and_then(|state| state.get("isPickerOpen").cloned());
            assert_eq!(
                (registered.availability, is_implemented, outcome),
                (CommandAvailability::Available, true, CommandOutcome::Completed),
                "command: {}",
                expected.id
            );
            assert_eq!(is_picker_open, Some(json!(true)), "the command opens the repository picker");
            continue;
        }
        let outcome = shell.run(expected.id, &[]);
        let status = shell.context.read(|app| StatusMessage::text(app).to_string());

        // Assert
        assert_eq!((registered.availability, is_implemented), (CommandAvailability::NotImplemented, false), "command: {}", expected.id);
        let expected_message = format!("{} is not available in Rustide yet.", expected.label.trim_end_matches("..."));
        assert_eq!(outcome, CommandOutcome::NotImplemented { message: expected_message.clone() }, "command: {}", expected.id);
        assert_eq!(status, expected_message, "command: {}", expected.id);
    }
}

/// Covers GITMENU-001: with a solution in no repository, the row of Create Git Repository... stands between Clone Repository... and Local Repositories...
#[test]
fn git_menu_when_the_solution_is_in_no_repository_should_show_create_git_repository() {
    // Arrange
    let shell = shell_after(RepositoryReading::NoRepository).expect("the shell can be set up");

    // Act
    let rows = rows(&shell);

    // Assert
    let commands: Vec<Option<&str>> = rows.iter().map(|row| row.get("command").and_then(Value::as_str)).collect();
    assert_eq!(commands.get(..3), Some([Some("file.clone-repository"), Some("git.create-repository"), None].as_slice()), "rows: {rows:?}");
    assert_eq!(rows.get(2).and_then(|row| row.get("label")), Some(&json!("Local Repositories...")), "rows: {rows:?}");
    assert_eq!(is_enabled(&shell, "git.commit-or-stash"), Some(false));
    assert_eq!(is_enabled(&shell, "git.manage-branches"), Some(true));
}

/// Covers GITMENU-003 and AGENTS.md rules 57 and 60: without the Git feature the Git menu is empty, the shell itself lists no Git command there, and the Git
/// feature fills the menu through the menu extension point.
#[test]
fn git_menu_when_the_git_feature_is_not_registered_should_be_empty_and_filled_by_its_menu_groups() {
    // Arrange
    let context = TestAppContext::single();
    let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));

    // Act
    let (without_feature, with_feature) = context
        .update(|app| {
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(host));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            let without_feature = git_menu_in(app);
            let (watch, events, _) = FolderWatch::with_reporter();
            let options = GitServiceOptions::new(Arc::new(FakeRepositoryReader::default()))
                .with_operation_runner(Arc::new(FakeOperationRunner::default()))
                .with_folder_watch(watch, events);
            let service = GitService::create(options, &solution, &documents, app).map_err(|error| error.to_string())?;
            let with_feature = git_menu_in(app);
            drop(service);
            Ok::<_, String>((without_feature, with_feature))
        })
        .expect("the shell and the Git feature can be set up");

    // Assert
    assert_eq!(without_feature.get("rows"), Some(&json!([])), "without the feature the menu has no rows: {without_feature}");
    assert_eq!(without_feature.get("isImplemented"), Some(&json!(false)), "an empty menu offers nothing that works: {without_feature}");
    assert!(main_menus().iter().any(|menu| menu.label == "Git" && menu.items.is_empty()), "the shell holds no list of Git's commands");
    let rows = with_feature.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    assert!(rows.iter().any(|row| row.get("command") == Some(&json!("git.commit-or-stash"))), "the feature fills the menu: {with_feature}");
    assert!(rows.iter().any(|row| row.get("label") == Some(&json!("Local Repositories..."))), "the feature fills the menu: {with_feature}");
}

/// Covers GITMENU-005, GITBASE-070 and NOTDONE-005: the command of View > Git Repository is a placeholder, so the feature that brings the window
/// replaces it and its rows turn normal.
#[test]
fn view_git_repository_when_its_feature_registers_it_should_replace_the_placeholder() {
    // Arrange
    let shell = shell_after(RepositoryReading::Ready(Box::new(snapshot()))).expect("the shell can be set up");

    // Act
    let registered = shell.context.update(|app| {
        let handler: CommandHandler = Rc::new(|_, _| Ok(()));
        CommandDispatcher::register(app, Command::new(CommandId::new("view.git-repository"), "Git Repository"), Some(handler))
    });
    let is_implemented = shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("view.git-repository")));

    // Assert
    assert!(registered.is_ok(), "the placeholder gives way to the command: {registered:?}");
    assert!(is_implemented, "the command of the Git Repository window works now");
}
