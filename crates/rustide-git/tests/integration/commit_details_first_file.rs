//! Integration tests for the file with which the details of a commit open (GITHISTORY-050, GITLINK-043).

use rustide_commands::CommandOutcome;
use rustide_editor_view::register_text_editor;
use rustide_user_interface::{ClosedFolder, ClosedFolders};
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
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

/// Returns the identifiers of the tabs with the details of a commit.
fn details_tabs(window: &RepositoryWindow) -> Vec<Value> {
    let documents = state(&window.git.shell, "shell.documents");
    let paths = documents.get("documents").and_then(Value::as_array).into_iter().flatten().filter_map(|entry| entry.get("path").cloned());
    paths.filter(|path| path.as_str().is_some_and(|named| named.starts_with("commit-details:"))).collect()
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

/// Covers GITHISTORY-050: the tab opens with the file that `path` names, and goes to another one when it is open already.
#[test]
fn open_commit_details_in_new_tab_when_a_path_is_named_should_show_that_file() {
    // Arrange
    let (mut window, commit) = window_with_files().expect("the window opens");

    // Act
    let first = window.run(OPEN, &[("commit", &commit), ("path", ".gitignore")]);
    wait_for_file(&mut window, ".gitignore");
    let second = window.run(OPEN, &[("commit", &commit), ("path", "src/Sale.cs")]);
    wait_for_file(&mut window, "Sale.cs");

    // Assert
    assert_eq!([first, second], [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(details_tabs(&window), [json!(format!("commit-details:0:{commit}"))]);
}

/// Covers GITHISTORY-050: when the commit does not change the file, the tab opens with the topmost one and the status bar says so.
#[test]
fn open_commit_details_in_new_tab_when_the_commit_does_not_change_the_path_should_say_so() {
    // Arrange
    let (mut window, commit) = window_with_files().expect("the window opens");

    // Act
    drop(window.run(OPEN, &[("commit", &commit), ("path", "src/Order.cs")]));
    wait_for_file(&mut window, "Zone.cs");

    // Assert
    let said = window.git.shell.context.read(rustide_user_interface::StatusMessage::text).to_string();
    assert!(said.contains("src/Order.cs is not one of the files of this commit"), "{said}");
}

/// Covers GITHISTORY-050 and COMPARE-105: an agent that names a closed path is refused with the sentence of the closed place, whether or not the commit has the
/// file and whether or not there is such a commit, and no tab opens. A path that is open to it is shown.
#[test]
fn open_commit_details_in_new_tab_when_an_agent_names_a_closed_path_should_refuse_and_open_nothing() {
    // Arrange
    let (mut window, commit) = window_with_files().expect("the window opens");
    let closed = ClosedFolder::new(window.repo.folder().join("private"), "This did not run. The folder is closed.");
    window.git.shell.context.update(|app| ClosedFolders::close(app, closed));
    let unknown = "0123456789".repeat(4);

    // Act
    let named = [(&commit, "private/kept.txt"), (&commit, "private/not-there.txt"), (&unknown, "private/kept.txt")];
    let refused = named.map(|(id, path)| run_as_agent(&window.git.shell, None, &[], OPEN, &[("commit", id), ("path", path)]));
    window.git.window.run_until_parked();
    let tabs = details_tabs(&window);
    let allowed = run_as_agent(&window.git.shell, None, &[], OPEN, &[("commit", &commit), ("path", "src/Sale.cs")]);
    wait_for_file(&mut window, "Sale.cs");

    // Assert
    let refusal = CommandOutcome::Failed { message: "This did not run. The folder is closed.".to_owned() };
    assert_eq!(refused, [refusal.clone(), refusal.clone(), refusal]);
    assert_eq!((tabs, allowed), (Vec::new(), CommandOutcome::Completed));
}

/// Covers GITLINK-043: a click on the id beside a line opens the details with the file of the note, under the path that it has in that commit.
#[test]
fn margin_link_when_clicked_should_open_the_details_with_the_file_of_the_note() {
    // Arrange
    let (mut window, _) = window_with_files().expect("the window opens");
    window.repo.write("src/Sale.cs", "sale\n").expect("the file can be written");
    window.repo.commit_file("app/First.cs", "first\n").expect("both can be committed");
    let changed = window.repo.git(["rev-parse", "HEAD"]).expect("the head").trim().to_owned();
    window.repo.git(["mv", "src/Sale.cs", "Sold.cs"]).expect("the file can be moved");
    window.repo.commit_file("later.txt", "later\n").expect("that can be committed");
    let file = window.repo.path("Sold.cs").to_string_lossy().into_owned();
    drop(window.run("git.refresh", &[]));
    window.git.shell.finish_reading();
    drop(window.run("git.toggle-annotate", &[("path", &file)]));
    drop(window.wait_state("git.annotations", |notes| notes["isReading"] == json!(false)));

    // Act
    let is_clicked = window.click("editor-margin-link-1");
    wait_for_file(&mut window, "Sale.cs");

    // Assert
    assert!(is_clicked);
    assert_eq!(details_tabs(&window), [json!(format!("commit-details:0:{changed}"))]);
}
