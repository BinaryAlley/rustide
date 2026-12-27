//! Integration tests for the file with which the details of a commit open (GITHISTORY-050, GITLINK-043).

use rustide_editor_view::register_text_editor;
use serde_json::{Value, json};

use crate::{
    compared_commits_tab::state,
    repository_window::{RepositoryWindow, example_repository},
};

/// The command that opens the details of a commit in a tab.
const OPEN: &str = "git.open-commit-details-in-new-tab";

/// Opens the window over a repository whose newest commit moves `src/Order.cs` to `src/Sale.cs` and changes files beside and in folders. Git names
/// `.gitignore` first, which is one of the last rows of the tree. Returns it with the id of that commit.
///
/// # Errors
///
/// Returns why that could not be set up.
fn window_with_files() -> Result<(RepositoryWindow, String), String> {
    let repository = example_repository();
    repository.write(".gitignore", "bin/\n").map_err(|error| error.to_string())?;
    repository.write("private/kept.txt", "kept\n").map_err(|error| error.to_string())?;
    repository.git(["mv", "src/Order.cs", "src/Sale.cs"]).map_err(|error| error.to_string())?;
    repository.commit_file("app/Zone.cs", "zone\n").map_err(|error| error.to_string())?;
    let commit = repository.git(["rev-parse", "HEAD"]).map_err(|error| error.to_string())?.trim().to_owned();
    let window = RepositoryWindow::open(repository)?;
    window.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    Ok((window, commit))
}

/// Waits until the comparison in the active tab is that of the file called `name`.
fn wait_for_file(window: &mut RepositoryWindow, name: &str) {
    let is_shown = |told: &Value| told.pointer("/right/name") == Some(&json!(name)) && told["differenceCount"].is_number();
    let last = window.wait_state("comparison.active", is_shown);
    assert!(is_shown(&last), "{name}: {last}");
}

/// Covers GITHISTORY-050: the details in the window and those in a tab open with the topmost file of the tree, not with the one that Git names first.
#[test]
fn commit_details_when_git_names_a_file_outside_folders_first_should_open_with_the_topmost() {
    // Arrange
    let (mut window, commit) = window_with_files().expect("the window opens");

    // Act
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    wait_for_file(&mut window, "Zone.cs");
    drop(window.run(OPEN, &[]));

    // Assert
    window.git.shell.wait_until("the tab is there", |shell| state(shell, "shell.documents").to_string().contains("commit-details:"));
    wait_for_file(&mut window, "Zone.cs");
}
