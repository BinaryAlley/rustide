//! Behavior tests for the Git Repository window in a repository where a branch of its own is called like one of the server, such as `origin/topic`
//! (GITHISTORY-013, GITHISTORY-015, GITHISTORY-021, GITHISTORY-061, GITHISTORY-090). Each row of the tree is about its own branch.

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::repository_window::{RepositoryWindow, example_repository};

/// The name that both branches have.
const NAME: &str = "origin/topic";

/// The whole name of the branch of this repository.
const LOCAL: &str = "refs/heads/origin/topic";

/// The whole name of the branch of the server.
const REMOTE: &str = "refs/remotes/origin/topic";

/// Opens the window for a repository with both branches: that of this repository is at the first commit of `main`, and that of the server at the commit of
/// `feature/cart-total`, which `main` does not have. Returns it with the ids of both commits.
///
/// # Errors
///
/// Returns why the repository or the window could not be set up.
fn open() -> Result<(RepositoryWindow, [String; 2]), String> {
    let repository = example_repository();
    for (name, commit) in [(LOCAL, "main~2"), (REMOTE, "feature/cart-total")] {
        repository.git(["update-ref", name, commit]).map_err(|error| error.to_string())?;
    }
    let ids = [LOCAL, REMOTE].map(|name| repository.git(["rev-parse", name]).unwrap_or_default());
    Ok((RepositoryWindow::open(repository)?, ids))
}

/// Returns the ids of the commits that `state` shows, the newest first.
fn commit_ids(state: &Value) -> Vec<&str> {
    state["commits"].as_array().into_iter().flatten().filter_map(|commit| commit["id"].as_str()).collect()
}

/// Returns the keys of the rows of the tree that `state` tells as added to the history.
fn toggled_rows(state: &Value) -> Vec<&str> {
    let rows = state["treeRows"].as_array().into_iter().flatten();
    rows.filter(|row| row["isToggled"] == json!(true)).filter_map(|row| row["key"].as_str()).collect()
}

/// Covers GITHISTORY-013 and GITHISTORY-090: the selected row stays the one of the server when the branches are read again, and so does its history.
#[test]
fn select_branch_when_a_local_branch_has_the_same_name_should_stay_at_the_branch_of_the_server() {
    for (whole, key, own) in [(REMOTE, "remote:origin/topic", 1), (LOCAL, "branch:origin/topic", 0)] {
        // Arrange
        let (mut window, ids) = open().expect("the window opens");

        // Act
        let outcome = window.run("git.select-branch", &[("branch", whole)]);
        window.wait_history(|state| commit_ids(state).first() == Some(&ids[own].as_str()));
        window.repo.git(["branch", "another", "main"]).expect("git works");
        window.git.shell.refresh();
        let after = window.wait_history(|state| state["treeRows"].to_string().contains("branch:another"));

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed);
        assert_eq!((after["selectedBranch"].as_str(), commit_ids(&after).first().copied()), (Some(key), Some(ids[own].as_str())), "{whole}: {after}");
    }
}

/// Covers GITHISTORY-013: View History of the row of the server shows that branch.
#[test]
fn view_history_when_a_whole_name_is_given_should_show_that_branch() {
    for (whole, key) in [(REMOTE, "remote:origin/topic"), (LOCAL, "branch:origin/topic"), (NAME, "branch:origin/topic")] {
        // Arrange
        let (mut window, _) = open().expect("the window opens");

        // Act
        window.run("view.git-repository", &[("branch", whole)]);

        // Assert
        let state = window.wait_history(|state| state["selectedBranch"] == json!(key));
        assert_eq!(state["selectedBranch"], json!(key), "{whole}");
    }
}

/// Covers GITHISTORY-015 and GITHISTORY-090: the branch of the server is added to the history and taken out by its whole name, its row alone shows that, and
/// the state tells which one it is. A short name stands for the branch of this repository, as in Git.
#[test]
fn toggle_branch_in_history_when_a_local_branch_has_the_same_name_should_add_the_named_one() {
    // Arrange
    let (mut window, ids) = open().expect("the window opens");
    window.run("git.toggle-branch-folder", &[("folder", "remotes/origin")]);

    // Act
    window.run("git.toggle-branch-in-history", &[("branch", REMOTE)]);
    let remote = window.wait_history(|state| state["toggledBranches"] != json!([]) && commit_ids(state).contains(&ids[1].as_str()));
    window.run("git.toggle-branch-in-history", &[("branch", NAME)]);
    let both = window.wait_history(|state| state["toggledBranches"].as_array().is_some_and(|all| all.len() == 2));
    window.run("git.toggle-branch-in-history", &[("branch", REMOTE)]);
    let local = window.wait_history(|state| state["toggledBranches"].as_array().is_some_and(|all| all.len() == 1));

    // Assert
    assert_eq!((&remote["toggledBranches"], toggled_rows(&remote)), (&json!([REMOTE]), vec!["remote:origin/topic"]), "{remote}");
    assert!(commit_ids(&remote).contains(&ids[1].as_str()), "{remote}");
    assert_eq!((&both["toggledBranches"], toggled_rows(&both).len()), (&json!([NAME, REMOTE]), 2), "{both}");
    assert_eq!((&local["toggledBranches"], toggled_rows(&local)), (&json!([NAME]), vec!["branch:origin/topic"]), "{local}");
}

/// Covers GITHISTORY-013 and GITHISTORY-015: the rows of the menu of the server's branch that show its history are about that one.
#[test]
fn branch_context_menu_when_a_local_branch_has_the_same_name_should_show_the_history_of_the_branch_of_the_server() {
    for (command, toggled) in [("git.toggle-branch-in-history", json!([REMOTE])), ("view.git-repository", json!([]))] {
        // Arrange
        let (mut window, ids) = open().expect("the window opens");
        window.run("git.toggle-branch-folder", &[("folder", "remotes/origin")]);
        let rows = window.state()["treeRows"].as_array().cloned().unwrap_or_default();
        let row = rows.iter().position(|row| row["key"] == json!("remote:origin/topic")).expect("the branch of the server is shown");
        window.right_click(format!("git-branches-row-{row}").leak());
        let index = window.context_menu().iter().position(|entry| entry["command"] == json!(command)).expect("the menu has the row");

        // Act
        let is_drawn = window.click(format!("menu-0-row-{index}").leak());

        // Assert
        let after = window.wait_history(|state| state["toggledBranches"] == toggled && commit_ids(state).first() == Some(&ids[1].as_str()));
        assert!(is_drawn, "{command}: the row is drawn");
        assert_eq!((&after["selectedBranch"], &after["toggledBranches"]), (&json!("remote:origin/topic"), &toggled), "{command}: {after}");
        assert_eq!(commit_ids(&after).first(), Some(&ids[1].as_str()), "{command}: {after}");
    }
}
