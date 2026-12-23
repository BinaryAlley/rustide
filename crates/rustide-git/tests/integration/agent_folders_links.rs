//! Behavior tests for an agent's Git commands on a path in its folders that a link leads outside (specs/git/shared-behavior.md, GITBASE-085, "Other
//! spellings"; specs/options/mcp-page.md, MCPOPTIONS-059).

use std::{cell::RefCell, fs, path::Path};

use rustide_commands::CommandOutcome;
use rustide_git::{ChangeKind, ChangeSection, RepositoryReading, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::{Override, link_folder};
use rustide_user_interface::{CHANGE_CLOSED_FILES, DELETE_FILES, DISCARD_UNSAVED_WORK, StateRegistry, StatusMessage};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, described, run_as_agent},
    changes_window::{ChangesWindow, modified, snapshot_of},
    git_shell::{GitShell, changed},
};

/// A command, the permissions that are on for the agent that runs it, and the path that the command names, seen from the solution's folder.
pub(crate) type Case = (&'static str, &'static [&'static str], &'static str);

/// Creates a temporary folder with the solution's folder `Shop`, in which `Linked` is a link to the folder `Outside` beside it and `Near` one to the folder
/// `Real` in the solution's folder. There are files behind both links.
#[expect(clippy::expect_used, reason = "the folders and links must be possible to make, or the test that asks for them fails")]
fn folders_with_links() -> TempDir {
    let root = tempfile::tempdir().expect("a temporary folder is made");
    let shop = root.path().join("Shop");
    let outside = root.path().join("Outside");
    let real = shop.join("Real");
    for folder in [&outside, &real] {
        fs::create_dir_all(folder).expect("the folder can be made");
    }
    for file in [outside.join("outside.txt"), outside.join("new.txt"), real.join("inside.txt")] {
        fs::write(file, "text\n").expect("the file can be written");
    }
    link_folder(&outside, &shop.join("Linked")).expect("the link can be made");
    link_folder(&real, &shop.join("Near")).expect("the link can be made");
    root
}

/// Opens the Git Changes window for the solution in the folder `Shop` under `root`, which is the repository's top folder too. A changed and a new file are
/// reached through the link that leads outside, and a changed one through the link that stays inside.
#[expect(clippy::expect_used, reason = "a window that cannot be set up must fail the test that works in it")]
fn window_with_links(root: &Path) -> ChangesWindow {
    let shop = root.join("Shop");
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(shop.clone()),
        files: Override::Fixed(vec![
            changed("Linked/new.txt", ChangeSection::Changes, ChangeKind::Added),
            modified("Linked/outside.txt"),
            modified("Near/inside.txt"),
        ]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::new().expect("the service can be created");
    shell.open_solution(&shop);
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the repository is read");
    ChangesWindow::new(shell).expect("the window opens")
}

/// Returns the path of `name` in the solution's folder under `root` as a command takes it.
fn path_in_shop(root: &Path, name: &str) -> String {
    name.split('/').fold(root.join("Shop"), |path, part| path.join(part)).to_string_lossy().into_owned()
}

/// Returns the state of the open question; its number is null while none is open.
pub(crate) fn question(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Returns whether a question is open.
pub(crate) fn is_asking(shell: &GitShell) -> bool {
    question(shell).get("id").is_some_and(|number| !number.is_null())
}

/// Returns whether the agent can learn that the file lies outside its folders: from what the command answered in `outcome`, or, as where a path leads is
/// looked up in the background, from the status bar or the repository's state afterwards.
pub(crate) fn is_told(shell: &GitShell, outcome: &CommandOutcome) -> bool {
    let answer = if let CommandOutcome::Failed { message } = outcome { message.clone() } else { String::new() };
    let status = shell.context.read(StatusMessage::text).to_string();
    [answer, status, shell.repository().to_string()].iter().any(|text| text.contains(OUTSIDE_REFUSAL))
}

/// Waits until the command that answered `outcome` was refused, asked, or started or ended an operation, and returns the operation that was handed to the
/// stand-in for Git, if any.
pub(crate) fn operation_after(shell: &GitShell, outcome: &CommandOutcome) -> Option<String> {
    let started = RefCell::new(None);
    shell.wait_until("the command was refused, asked, or did something", |waiting| {
        if let Some(operation) = waiting.next_operation() {
            started.replace(Some(described(operation.operation())));
        }
        let state = waiting.repository();
        let operations = state.get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
        let has_ended = operations.iter().any(|operation| operation.get("result") != Some(&json!("running")));
        started.borrow().is_some() || has_ended || is_asking(waiting) || is_told(waiting, outcome)
    });
    started.into_inner()
}

/// Covers GITBASE-085, "Other spellings", "So is a path that a link leads outside", and MCPOPTIONS-059: an agent's Stage, Undo Changes, the three commands that
/// ignore a file, and Delete are refused for a file that is reached through a link in the solution's folder that leads outside, and Stage and Undo Changes for
/// the link itself, whatever the agent's permissions. No operation starts and no question opens.
#[test]
fn commands_when_a_link_leads_an_agents_path_outside_its_folders_should_be_refused_and_start_nothing() {
    // Arrange
    let cases: [Case; 8] = [
        ("git.stage", &[], "Linked/outside.txt"),
        ("git.stage", &[], "Linked"),
        ("git.undo-changes", &[DISCARD_UNSAVED_WORK.name], "Linked/outside.txt"),
        ("git.undo-changes", &[DISCARD_UNSAVED_WORK.name], "Linked"),
        ("git.ignore-and-untrack", &[CHANGE_CLOSED_FILES.name], "Linked/outside.txt"),
        ("git.ignore-file", &[CHANGE_CLOSED_FILES.name], "Linked/new.txt"),
        ("git.ignore-extension", &[CHANGE_CLOSED_FILES.name], "Linked/new.txt"),
        ("git.delete-changed-file", &[DELETE_FILES.name], "Linked/new.txt"),
    ];
    let mut seen = Vec::new();

    for (command, names_on, name) in cases {
        let folders = folders_with_links();
        let changes = window_with_links(folders.path());

        // Act
        let outcome = run_as_agent(&changes.git.shell, None, names_on, command, &[("path", &path_in_shop(folders.path(), name))]);

        let operation = operation_after(&changes.git.shell, &outcome);
        seen.push((command, name, operation, is_asking(&changes.git.shell), is_told(&changes.git.shell, &outcome)));
    }

    // Assert
    assert_eq!(seen, cases.map(|(command, _, name)| (command, name, None, false, true)));
}

/// Covers GITBASE-085, "Other spellings", from its other side: a link that stays in the solution's folder leads to no file outside, so an agent stages and
/// undoes a file that is reached through it.
#[test]
fn commands_when_a_link_stays_in_an_agents_folders_should_work() {
    // Arrange
    let folders = folders_with_links();
    let path = path_in_shop(folders.path(), "Near/inside.txt");
    let staging = window_with_links(folders.path());
    let undoing = window_with_links(folders.path());

    // Act
    let staged = run_as_agent(&staging.git.shell, None, &[], "git.stage", &[("path", &path)]);
    let undone = run_as_agent(&undoing.git.shell, None, &[DISCARD_UNSAVED_WORK.name], "git.undo-changes", &[("path", &path)]);

    // Assert
    assert_eq!(operation_after(&staging.git.shell, &staged).as_deref(), Some("stage Near/inside.txt"), "{staged:?}");
    assert_eq!(operation_after(&undoing.git.shell, &undone), None, "{undone:?}");
    assert_eq!(question(&undoing.git.shell).get("kind"), Some(&json!("git.undo-changes")), "{undone:?}");
}

/// Covers GITBASE-085 with GITCHANGES-060, GITCHANGES-062 and GITCHANGES-065: the folders are the agent's only, so the same commands work for a person on the
/// files behind the link that leads outside.
#[test]
fn commands_when_a_link_leads_a_persons_path_outside_the_solution_folder_should_work() {
    // Arrange
    let cases = [
        ("git.stage", "Linked/outside.txt", "stage Linked/outside.txt"),
        ("git.undo-changes", "Linked/outside.txt", "undo Linked/outside.txt"),
        ("git.ignore-and-untrack", "Linked/outside.txt", "ignore /Linked/outside.txt"),
        ("git.ignore-file", "Linked/new.txt", "ignore /Linked/new.txt"),
        ("git.ignore-extension", "Linked/new.txt", "ignore *.txt"),
        ("git.delete-changed-file", "Linked/new.txt", "delete Linked/new.txt"),
    ];
    let mut seen = Vec::new();

    for (command, name, _) in cases {
        let folders = folders_with_links();
        let mut changes = window_with_links(folders.path());

        // Act
        let mut outcome = changes.run(command, &[("path", &path_in_shop(folders.path(), name))]);

        if is_asking(&changes.git.shell) {
            let number = question(&changes.git.shell).get("id").map_or_default(Value::to_string);
            outcome = changes.run("window.answer-question", &[("question", &number), ("answer", "undo")]);
        }
        seen.push((command, name, operation_after(&changes.git.shell, &outcome)));
    }

    // Assert
    assert_eq!(seen, cases.map(|(command, name, expected)| (command, name, Some(expected.to_owned()))));
}
