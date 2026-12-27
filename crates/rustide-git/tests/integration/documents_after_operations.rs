//! Integration tests for what open documents show after an operation of Git has written their files (specs/git/shared-behavior.md, GITBASE-052).

use std::{thread, time::Duration};

use rustide_editor_view::register_text_editor;
use rustide_git::fixtures::TestRepository;

use crate::repository_window::RepositoryWindow;

/// The file that is open.
const FILE: &str = "a.txt";

/// Makes a repository with [`FILE`] as `committed` in its only commit, and opens the window on it with the file in a tab, after `prepare` was there.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn window_with_open_file(prepare: impl FnOnce(&TestRepository)) -> RepositoryWindow {
    let repository = TestRepository::new().expect("git works");
    repository.write(FILE, "committed\n").expect("the folder is writable");
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "start"]).expect("git works");
    prepare(&repository);
    let mut window = RepositoryWindow::open_changes_only(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("the editor can be registered");
    let path = window.repo.path(FILE).to_string_lossy().into_owned();
    window.run("file.open-file", &[("path", &path)]);
    window.git.window.run_until_parked();
    window
}

/// Waits until the open document shows a text that begins with `beginning`, and returns what it shows.
fn wait_for_text(window: &mut RepositoryWindow, beginning: &str) -> String {
    let path = window.repo.path(FILE);
    let text = |known: &RepositoryWindow| {
        let shell = &known.git.shell;
        shell.context.read(|app| shell.documents.read(app).find(&path)?.text_snapshot(app)).map_or_default(|snapshot| snapshot.to_text())
    };
    for _ in 0..2_000 {
        window.git.shell.finish_reading();
        window.git.window.run_until_parked();
        if text(window).starts_with(beginning) {
            break;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    text(window)
}

/// Covers GITBASE-052: a document takes the text that a stash, or bringing it back, has written.
#[test]
fn stash_when_a_document_is_open_should_show_what_is_on_disk() {
    // Arrange
    let mut window = window_with_open_file(|repository| repository.write(FILE, "changed\n").expect("the folder is writable"));
    let before = wait_for_text(&mut window, "changed\n");

    // Act
    window.run("git.stash-all", &[]);
    let stashed = wait_for_text(&mut window, "committed\n");
    let stash = window.repo.git(["rev-parse", "stash@{0}"]).expect("git works").trim().to_owned();
    window.wait_state("git.stashes", |state| state["stashes"].as_array().is_some_and(|stashes| !stashes.is_empty()));
    window.run("git.pop-stash", &[("stash", &stash)]);
    let popped = wait_for_text(&mut window, "changed\n");

    // Assert
    assert_eq!([before, stashed, popped], ["changed\n", "committed\n", "changed\n"]);
}

/// Covers GITBASE-052: a document takes the text that a merge has written, also when the merge stopped at a conflict.
#[test]
fn merge_branch_when_a_document_is_open_should_show_what_is_on_disk() {
    for (case, own_change, expected) in [("without a conflict", None, "topic\n"), ("with a conflict", Some("own\n"), "<<<<<<<")] {
        // Arrange
        let commit = |repository: &TestRepository, text: &str| {
            repository.write(FILE, text).expect("the folder is writable");
            repository.git(["commit", "--quiet", "--all", "--message", "change"]).expect("git works");
        };
        let mut window = window_with_open_file(|repository| {
            repository.git(["checkout", "--quiet", "-b", "topic"]).expect("git works");
            commit(repository, "topic\n");
            repository.git(["checkout", "--quiet", "main"]).expect("git works");
            if let Some(text) = own_change {
                commit(repository, text);
            }
        });
        let before = wait_for_text(&mut window, own_change.unwrap_or("committed\n"));

        // Act
        window.run("git.merge-branch", &[("branch", "topic")]);
        window.answer("merge");
        let after = wait_for_text(&mut window, expected);

        // Assert
        assert_eq!(before, own_change.unwrap_or("committed\n"), "case: {case}");
        assert!(after.starts_with(expected), "case: {case}, {after}");
    }
}
