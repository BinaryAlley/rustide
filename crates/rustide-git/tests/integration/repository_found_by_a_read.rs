//! Behavior tests for dialogs that are open when a read finds another repository around the solution than before (GITBASE-104).

use gpui::{Modifiers, VisualTestContext, px, size};
use rustide_git::{fixtures::TestRepository, register_git_changes_window};
use serde_json::json;

use crate::{
    branches_support::{branch_dialog, finish_all},
    git_shell::{GitShell, field},
    git_window::GitWindow,
};

/// The folder of the solution, inside the outer repository.
const INNER: &str = "inner";

/// Returns the names of the branches of the repository in the folder of the solution, or in the folder around it when that has none.
fn branches_in(repository: &TestRepository, name: &str) -> String {
    let folder = if name.is_empty() { repository.folder() } else { repository.path(name) };
    repository.git_in(&folder, ["branch", "--format=%(refname:short)"], b"").unwrap_or_default().trim().to_owned()
}

/// Returns the window of the dialog that is open beside the main window `window`, once it has drawn.
fn dialog_window(window: &mut GitWindow) -> Option<VisualTestContext> {
    window.window.run_until_parked();
    window.shell.context.run_until_parked();
    let main = window.window.update(|shown, _| shown.window_handle());
    let handle = window.shell.context.windows().into_iter().find(|handle| *handle != main)?;
    let dialog = VisualTestContext::from_window(handle, &window.shell.context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Covers GITBASE-104: what is open for one repository never acts in another one. The dialog that renames the branch `main` of a repository was opened, and
/// then another program made a repository in the folder of the solution, which the next read finds. The dialog stays open and renames `main` of the new one.
#[test]
fn rename_dialog_when_a_read_finds_another_repository_should_rename_nothing_there() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("inner/a.txt", "outer\n").expect("git works");
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.path(INNER));
    shell.finish_reading();
    let mut window =
        GitWindow::with_tool_windows(shell, |app, service, docking| register_git_changes_window(app, service, docking).map_err(|error| error.to_string()))
            .expect("the changes window registers");
    window.window.simulate_resize(size(px(1_800.0), px(1_000.0)));
    window.shell.run("git.rename-branch", &[("branch", "main")]);
    let mut dialog = dialog_window(&mut window).expect("the dialog opens");
    dialog.simulate_keystrokes("ctrl-a");
    dialog.simulate_input("trunk");
    dialog.run_until_parked();
    let opened = branch_dialog(&window.shell);
    let outer = field(&window.shell.repository(), "/topFolder");
    for arguments in [["init", "--quiet"].as_slice(), &["add", "--all"], &["commit", "--quiet", "--message", "inner"]] {
        repository.git_in(&repository.path(INNER), arguments, b"").expect("git works");
    }
    window.shell.refresh();
    window.shell.finish_reading();
    window.window.run_until_parked();
    let inner = field(&window.shell.repository(), "/topFolder");

    // Act
    let button = dialog_window(&mut window).and_then(|mut shown| Some((shown.debug_bounds("git-branch-rename")?, shown)));
    if let Some((bounds, mut shown)) = button {
        shown.simulate_click(bounds.center(), Modifiers::none());
        shown.run_until_parked();
        finish_all(&mut window.shell);
    }

    // Assert
    assert_eq!((opened.get("kind"), opened.get("name")), (Some(&json!("rename")), Some(&json!("trunk"))), "{opened}");
    assert_ne!(outer, inner, "the read has found the other repository");
    assert_eq!(branches_in(&repository, INNER), "main", "the dialog was for a branch of the repository around it");
    assert_eq!(branches_in(&repository, ""), "main");
}
