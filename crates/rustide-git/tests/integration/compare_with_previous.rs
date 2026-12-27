//! Integration tests for Compare with Previous, which compares a file of a commit with the version before (COMPARE-072, GITHISTORY-050, GITSTASH-026).

use std::{fs, io};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_git::{
    CHANGES_LIST_VIEW, ChangeKind, CommitFile, CommitPerson, HistoryCommit, RepositoryPath, Stash,
    fixtures::{RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_user_interface::{ClosedFolder, ClosedFolders, CommandDispatcher, SettingsRegistry, StateRegistry, active_document};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, end_of_command, path_in_repository, run_as_agent, window_above_the_solution},
    changes_window::{ChangesWindow, snapshot_of},
    compare_staged::{line_above_one_editor, shown},
    compared_commits_tab::state,
    git_shell::{GitShell, work_path},
    repository_window::{RepositoryWindow, example_repository},
};

/// The command.
const COMPARE: &str = "git.compare-with-previous";

/// The command that chooses a file in the details of a commit.
const CHOOSE: &str = "git.choose-commit-file";

/// The command that collapses or expands a folder in the details of a commit.
const TOGGLE_FOLDER: &str = "git.toggle-commit-folder";

/// The commit whose files are compared.
const COMMIT: &str = "c1c2c3c4c5c6c7c8c9c0c1c2c3c4c5c6c7c8c9c0";

/// Its first parent.
const PARENT: &str = "a1a2a3a4a5a6a7a8a9a0a1a2a3a4a5a6a7a8a9a0";

/// The other parent of a merge.
const OTHER_PARENT: &str = "b1b2b3b4b5b6b7b8b9b0b1b2b3b4b5b6b7b8b9b0";

/// Returns [`COMMIT`] with `parents`.
fn commit_with(parents: &[&str]) -> HistoryCommit {
    let person = CommitPerson { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned() };
    HistoryCommit {
        id: COMMIT.to_owned(),
        parents: parents.iter().map(|parent| (*parent).to_owned()).collect(),
        message: "change".to_owned(),
        author: person.clone(),
        committer: person,
        author_date: String::new(),
        committer_date: String::new(),
        is_outgoing: false,
        is_incoming: false,
    }
}

/// Returns `path` as Git has it.
fn place(path: &str) -> RepositoryPath {
    RepositoryPath::from_bytes(path.as_bytes().to_vec())
}

/// Returns the file `path` of a commit, which was `old_path` before.
fn file(path: &str, kind: ChangeKind, old_path: Option<&str>) -> CommitFile {
    CommitFile { path: place(path), old_path: old_path.map(place), kind }
}

/// Lets Git in `changes` know [`COMMIT`] with `parents` and `files`, and a text for each commit and path of `texts`.
fn add_commit(changes: &ChangesWindow, parents: &[&str], files: Vec<CommitFile>, texts: &[(&str, &str, &str)]) {
    let reader = &changes.git.shell.reader;
    reader.add_commit(commit_with(parents));
    reader.answer_commit_files(COMMIT, files);
    for (commit, path, text) in texts {
        reader.answer_committed_file(commit, path, Some(text));
    }
}

/// Opens the Git Repository window over `repository`, with the text editor and its states.
///
/// # Errors
///
/// Returns why that could not be set up.
fn open(repository: TestRepository) -> Result<RepositoryWindow, String> {
    let window = RepositoryWindow::open(repository)?;
    window.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    Ok(window)
}

/// Runs the comparison of `path` in `commit`.
fn compare(changes: &mut ChangesWindow, path: &str, commit: &str) -> CommandOutcome {
    let outcome = changes.run(COMPARE, &[("path", &work_path(path).to_string_lossy()), ("commit", commit)]);
    changes.git.window.run_until_parked();
    outcome
}

/// Covers COMPARE-072, COMPARE-011 and COMPARE-012: the version of the commit is compared with that of its parent, and the title names the commit.
#[test]
fn compare_with_previous_when_the_commit_changes_the_file_should_compare_it_with_the_parent() {
    // Arrange
    let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");
    let texts = [(PARENT, "src/Cart.cs", "one\n"), (COMMIT, "src/Cart.cs", "two\n")];
    add_commit(&changes, &[PARENT], vec![file("src/Cart.cs", ChangeKind::Modified, None)], &texts);

    // Act
    let outcome = compare(&mut changes, "src/Cart.cs", COMMIT);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let (names, shown_texts) = shown(&changes).expect("a comparison is shown");
    assert_eq!(names, ["Cart.cs (a1a2a3a4)", "Cart.cs (c1c2c3c4)"]);
    assert_eq!(shown_texts, ["one\n", "two\n"]);
    let title = changes.git.shell.context.read(|app| active_document(app).map(|entry| entry.title(app).to_string()));
    assert_eq!(title.as_deref(), Some("Diff - Cart.cs (c1c2c3c4)"));
}

/// Covers COMPARE-072 and COMPARE-064: the first commit, a new, a deleted and a renamed file, and a merge, which the name at the left tells.
#[test]
fn compare_with_previous_when_a_version_is_special_should_name_it() {
    let missing = "Does not exist";
    let cases = [
        ("the first commit", vec![], file("New.cs", ChangeKind::Added, None), [format!("New.cs ({missing})"), "New.cs (c1c2c3c4)".to_owned()], ["", "new\n"]),
        ("a new file", vec![PARENT], file("New.cs", ChangeKind::Added, None), [format!("New.cs ({missing})"), "New.cs (c1c2c3c4)".to_owned()], ["", "new\n"]),
        (
            "a deleted file",
            vec![PARENT],
            file("Old.cs", ChangeKind::Deleted, None),
            ["Old.cs (a1a2a3a4)".to_owned(), format!("Old.cs ({missing})")],
            ["old\n", ""],
        ),
        (
            "a renamed file",
            vec![PARENT],
            file("New.cs", ChangeKind::Renamed, Some("Old.cs")),
            ["Old.cs (a1a2a3a4)".to_owned(), "New.cs (c1c2c3c4)".to_owned()],
            ["old\n", "new\n"],
        ),
        (
            "a merge",
            vec![PARENT, OTHER_PARENT],
            file("New.cs", ChangeKind::Modified, Some("Old.cs")),
            ["Old.cs (a1a2a3a4, first parent)".to_owned(), "New.cs (c1c2c3c4)".to_owned()],
            ["old\n", "new\n"],
        ),
    ];
    for (case, parents, changed, names, texts) in cases {
        // Arrange
        let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");
        let path = changed.path.to_text();
        add_commit(&changes, &parents, vec![changed], &[(PARENT, "Old.cs", "old\n"), (COMMIT, "New.cs", "new\n")]);

        // Act
        compare(&mut changes, &path, COMMIT);

        // Assert
        assert_eq!(shown(&changes), Some((names, texts.map(str::to_owned))), "case: {case}, message bar: {}", changes.bar_text());
    }
}

/// Covers COMPARE-012, COMPARE-072 and COMPARE-101: with one editor for both, the line above names the version before too, and says when it is only the first
/// parent of a merge. The state has the commits alone.
#[test]
fn compare_with_previous_when_shown_in_one_editor_should_name_both_versions() {
    let cases = [
        (vec![PARENT], None, "New.cs (a1a2a3a4) \u{2192} New.cs (c1c2c3c4)"),
        (vec![PARENT, OTHER_PARENT], None, "New.cs (a1a2a3a4, first parent) \u{2192} New.cs (c1c2c3c4)"),
        (vec![PARENT], Some("Old.cs"), "Old.cs (a1a2a3a4) \u{2192} New.cs (c1c2c3c4)"),
    ];
    for (parents, old_path, expected) in cases {
        // Arrange
        let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");
        changes.git.shell.context.update(register_text_editor).expect("the editor registers once");
        let texts = [(PARENT, old_path.unwrap_or("New.cs"), "old\n"), (COMMIT, "New.cs", "new\n")];
        add_commit(&changes, &parents, vec![file("New.cs", ChangeKind::Modified, old_path)], &texts);

        // Act
        compare(&mut changes, "New.cs", COMMIT);

        // Assert
        let versions = [json!("a1a2a3a4"), json!("c1c2c3c4")];
        assert_eq!(line_above_one_editor(&mut changes.git.shell), Some((expected.to_owned(), versions)), "parents: {}, before: {old_path:?}", parents.len());
    }
}

/// Covers COMPARE-072 and COMPARE-106: a file that the commit does not change, and what is no commit, are told in the message bar, and nothing opens.
#[test]
fn compare_with_previous_when_there_is_nothing_to_compare_should_say_so() {
    for (case, path, commit, said) in [("another file", "Other.cs", COMMIT, "does not change"), ("no commit", "New.cs", "HEAD", "no commit")] {
        // Arrange
        let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");
        add_commit(&changes, &[PARENT], vec![file("New.cs", ChangeKind::Added, None)], &[]);

        // Act
        compare(&mut changes, path, commit);

        // Assert
        let bar = changes.bar_text();
        assert!(bar.contains(said) && !bar.contains("Other.cs"), "case: {case}, message bar: {bar}");
        assert_eq!(shown(&changes), None, "case: {case}");
    }
}

/// Covers COMPARE-072: without a commit it is the one whose files are shown, and without one of these the command says so.
#[test]
fn compare_with_previous_when_no_commit_is_named_should_take_the_one_that_is_shown() {
    // Arrange
    let mut window = open(example_repository()).expect("the window opens");
    let head = window.repo.git(["rev-parse", "HEAD"]).expect("the head");
    let path = window.repo.path("src/Order.cs").to_string_lossy().into_owned();

    // Act
    let without = window.run(COMPARE, &[("path", &path)]);
    drop(window.run("git.show-commit-details", &[("commit", head.trim())]));
    drop(window.wait_state("git.commit-files", |files| files.get("fileCount") == Some(&json!(1))));
    let outcome = window.run(COMPARE, &[("path", &path)]);
    wait_for_tab(&window);
    let state = window.wait_state("comparison.active", |state| state.get("differenceCount").is_some_and(Value::is_number));

    // Assert
    assert!(matches!(without, CommandOutcome::Failed { .. }), "{without:?}");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((&state["left"]["version"], &state["addedLineCount"]), (&json!("Does not exist"), &json!(1)), "{state}");
}

/// Waits until a comparison is the active tab.
fn wait_for_tab(window: &RepositoryWindow) {
    window.git.shell.wait_until("a comparison is the active tab", |shell| {
        let active = shell.context.read(|app| active_document(app).map(|entry| entry.path().to_path_buf()));
        active.is_some_and(|path| path.to_string_lossy().starts_with("comparison:"))
    });
}

/// Covers COMPARE-072 and GITHISTORY-050: the details of a commit hold the comparison of the topmost file, then that of the file that is selected, and none
/// once they are closed. It is no tab, and the commands and the state of comparisons act on it.
#[test]
fn commit_details_when_shown_should_hold_the_comparison_of_the_chosen_file() {
    // Arrange
    let repository = example_repository();
    repository.write("src/Order.cs", "order\nsecond\n").expect("the file can be written");
    repository.write("src/Zone.cs", "zone\n").expect("the file can be written");
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "two files"]).expect("git works");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("the head").trim().to_owned();
    let mut window = open(repository).expect("the window opens");
    let is_of = |state: &Value, name: &str| state["right"]["name"] == json!(name) && state["differenceCount"].is_number();

    // Act
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    let first = window.wait_state("comparison.active", |state| is_of(state, "Order.cs"));
    let is_drawn = window.is_drawn("git-details-comparison-view");
    window.click_at("git-commit-files-row-2");
    let second = window.wait_state("comparison.active", |state| is_of(state, "Zone.cs"));
    let went = window.run("comparison.go-to-difference", &[("index", "0")]);
    let documents = window.git.state("shell.documents");
    drop(window.run("git.close-commit-details", &[]));
    let closed = window.wait_state("comparison.active", Value::is_null);

    // Assert
    assert_eq!((&first["left"]["version"], &first["addedLineCount"]), (&json!(short_parent(&window)), &json!(1)), "{first}");
    assert_eq!(first["right"]["version"].as_str(), commit.get(..8), "{first}");
    assert!(is_drawn, "the comparison is drawn in the details");
    assert_eq!(second["left"]["version"], json!("Does not exist"), "{second}");
    assert_eq!(went, CommandOutcome::Completed);
    assert_eq!(documents["documents"].as_array().map(Vec::len), Some(1), "{documents}");
    assert_eq!(closed, Value::Null);
}

/// Returns whether `state` tells the comparison of the file called `name`, with its differences.
fn is_comparison_of(state: &Value, name: &str) -> bool {
    state.pointer("/right/name") == Some(&json!(name)) && state.get("differenceCount").is_some_and(Value::is_number)
}

/// Opens the window over a repository whose newest commit changes `src/Order.cs` and adds `src/Zone.cs`, and returns it with the id of that commit.
///
/// # Errors
///
/// Returns why that could not be set up.
fn window_with_two_files() -> Result<(RepositoryWindow, String), String> {
    let repository = example_repository();
    repository.write("src/Order.cs", "order\nsecond\n").map_err(|error| error.to_string())?;
    repository.commit_file("src/Zone.cs", "zone\n").map_err(|error| error.to_string())?;
    let commit = repository.git(["rev-parse", "HEAD"]).map_err(|error| error.to_string())?.trim().to_owned();
    Ok((open(repository)?, commit))
}

/// Covers GITHISTORY-050 and COMPARE-072: the tab with the details of a commit holds the comparison of the topmost file, then that of the file that is clicked,
/// and a double click opens a tab of its own. The details in the window keep their own file.
#[test]
fn commit_details_tab_when_opened_should_hold_the_comparison_of_the_chosen_file() {
    // Arrange
    let (mut window, commit) = window_with_two_files().expect("the window opens");
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));

    // Act
    let opened = window.run("git.open-commit-details-in-new-tab", &[]);
    let first = window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
    let is_drawn = window.is_drawn("git-commit-details-tab") && window.is_drawn("git-details-comparison-view");
    window.click_at("git-commit-files-row-2");
    let second = window.wait_state("comparison.active", |state| is_comparison_of(state, "Zone.cs"));
    let went = window.run("comparison.go-to-difference", &[("index", "0")]);
    drop(window.git.shell.run("view.git-repository", &[]));
    let in_the_window = window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(is_drawn, "the tab draws the comparison");
    assert_eq!((&first["left"]["version"], first["right"]["version"].as_str()), (&json!(short_parent(&window)), commit.get(..8)), "{first}");
    assert_eq!(second["left"]["version"], json!("Does not exist"), "{second}");
    assert_eq!(went, CommandOutcome::Completed);
    assert!(is_comparison_of(&in_the_window, "Order.cs"), "{in_the_window}");
}

/// Covers COMPARE-072 and COMPARE-100: the command chooses a file in the details, in the window and in a tab, and answers one that the commit does not change
/// with a message. Without details it cannot run.
#[test]
fn choose_commit_file_when_run_should_show_the_comparison_of_that_file() {
    for is_in_a_tab in [false, true] {
        // Arrange
        let (mut window, commit) = window_with_two_files().expect("the window opens");
        let was_enabled = window.git.shell.is_enabled(CHOOSE);
        drop(window.run("git.show-commit-details", &[("commit", &commit)]));
        window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
        if is_in_a_tab {
            drop(window.run("git.open-commit-details-in-new-tab", &[]));
            window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
        }

        // Act
        let outcome = window.run(CHOOSE, &[("path", "src/Zone.cs")]);

        // Assert
        assert_eq!((was_enabled, outcome), (false, CommandOutcome::Completed), "in a tab: {is_in_a_tab}");
        let state = window.wait_state("comparison.active", |state| is_comparison_of(state, "Zone.cs"));
        assert!(is_comparison_of(&state, "Zone.cs"), "in a tab: {is_in_a_tab}, {state}");
        let CommandOutcome::Failed { message } = window.run(CHOOSE, &[("path", "src/Cart.cs")]) else { panic!("in a tab: {is_in_a_tab}: it must fail") };
        assert!(message.contains("not one of the files"), "in a tab: {is_in_a_tab}, {message}");
    }
}

/// Covers COMPARE-104 and COMPARE-105: an agent chooses a file in its folders. It is refused any path that is closed to it, whether or not the commit has the
/// file, also when the file was at one before, and what is shown stays.
#[test]
fn choose_commit_file_when_an_agent_runs_it_should_stay_in_its_folders() {
    for is_in_a_tab in [false, true] {
        // Arrange
        let repository = example_repository();
        repository.commit_file(".rustide/secret.txt", "a line that nobody else has\nand another one\n").expect("git works");
        repository.write("src/Order.cs", "order\nsecond\n").expect("the file can be written");
        repository.write(".rustide/kept.txt", "kept\n").expect("the file can be written");
        repository.git(["mv", ".rustide/secret.txt", "src/Moved.txt"]).expect("git works");
        repository.commit_file("src/Zone.cs", "zone\n").expect("git works");
        repository.git(["add", "--all", "--force"]).expect("git works");
        repository.git(["commit", "--quiet", "--amend", "--no-edit"]).expect("git works");
        let commit = repository.git(["rev-parse", "HEAD"]).expect("the head").trim().to_owned();
        let mut window = open(repository).expect("the window opens");
        let closed = ClosedFolder::new(window.repo.folder().join(".rustide"), "This did not run. The folder is closed.");
        window.git.shell.context.update(|app| ClosedFolders::close(app, closed));
        drop(window.run("git.show-commit-details", &[("commit", &commit)]));
        drop(window.wait_state("git.commit-files", |files| files["fileCount"] == json!(4)));
        if is_in_a_tab {
            drop(window.run("git.open-commit-details-in-new-tab", &[]));
        }
        window.wait_state("comparison.active", |state| is_comparison_of(state, "kept.txt"));
        let choose = |shell: &GitShell, path: &str| run_as_agent(shell, None, &[], CHOOSE, &[("path", path)]);

        // Act
        let refused = [".rustide/kept.txt", ".rustide/not-there.txt", "src/Moved.txt"].map(|path| choose(&window.git.shell, path));
        let still = window.git.state("comparison.active");
        let chosen = choose(&window.git.shell, "src/Zone.cs");
        let missing = choose(&window.git.shell, "src/not-there.txt");

        // Assert
        let [CommandOutcome::Failed { message }, others @ ..] = &refused else { panic!("in a tab: {is_in_a_tab}: {refused:?}") };
        assert_eq!(message, "This did not run. The folder is closed.", "in a tab: {is_in_a_tab}");
        assert!(others.iter().all(|other| *other == refused[0]), "in a tab: {is_in_a_tab}: {refused:?}");
        assert!(is_comparison_of(&still, "kept.txt"), "in a tab: {is_in_a_tab}: {still}");
        assert_eq!(end_of_command(&window.git.shell, &chosen), ("finished".to_owned(), None), "in a tab: {is_in_a_tab}");
        let (status, reason) = end_of_command(&window.git.shell, &missing);
        assert!(status == "failed" && reason.is_some_and(|told| told.contains("not one of the files")), "in a tab: {is_in_a_tab}");
        let state = window.wait_state("comparison.active", |state| is_comparison_of(state, "Zone.cs"));
        assert!(is_comparison_of(&state, "Zone.cs"), "in a tab: {is_in_a_tab}: {state}");
    }
}

/// Returns the short id of the commit before the newest one.
fn short_parent(window: &RepositoryWindow) -> String {
    window.repo.git(["rev-parse", "HEAD~1"]).unwrap_or_default().trim().chars().take(8).collect()
}

/// Covers COMPARE-072 and GITHISTORY-050: a double click on a file in the details of a commit compares it as that commit has it, and so does the row of its
/// menu, which is not marked as missing any more.
#[test]
fn details_file_when_double_clicked_or_chosen_in_the_menu_should_be_compared_with_the_version_before() {
    for is_from_menu in [false, true] {
        // Arrange
        let repository = example_repository();
        repository.commit_file("src/Order.cs", "order\nsecond\n").expect("git works");
        let commit = repository.git(["rev-parse", "HEAD"]).expect("the head").trim().to_owned();
        repository.commit_file("src/Order.cs", "order\nsecond\nthird\n").expect("git works");
        let mut window = open(repository).expect("the window opens");
        drop(window.run("git.show-commit-details", &[("commit", &commit)]));
        drop(window.wait_state("git.commit-files", |files| files.get("fileCount") == Some(&json!(1))));

        // Act
        if is_from_menu {
            window.right_click("git-commit-files-row-1");
            let menu = window.context_menu();
            let index = menu.iter().position(|row| row.get("command") == Some(&json!(COMPARE))).expect("the menu has the row");
            assert_eq!(menu[index].get("isImplemented"), Some(&json!(true)), "{menu:?}");
            assert!(window.click(format!("menu-0-row-{index}").leak()), "the row is drawn");
        } else {
            window.double_click("git-commit-files-row-1");
        }
        wait_for_tab(&window);
        let state = window.wait_state("comparison.active", |state| state.get("differenceCount").is_some_and(Value::is_number));

        // Assert
        assert_eq!((&state["addedLineCount"], &state["removedLineCount"]), (&json!(1), &json!(0)), "from the menu: {is_from_menu}, {state}");
        assert_eq!(state["right"]["version"].as_str(), commit.get(..8), "from the menu: {is_from_menu}, {state}");
    }
}
/// Covers COMPARE-072 and GITSTASH-026: a file of a stash is compared with the commit the stash is based on, also one that Git did not know.
#[test]
fn compare_with_previous_when_the_commit_is_a_stash_should_compare_with_its_base() {
    for (path, left, added) in [("src/Order.cs", None, 1), ("untracked.txt", Some("Does not exist"), 1)] {
        // Arrange
        let repository = example_repository();
        repository.write("src/Order.cs", "order\nmore\n").expect("the file can be written");
        repository.write("untracked.txt", "untracked\n").expect("the file can be written");
        repository.git(["stash", "push", "--quiet", "--include-untracked"]).expect("git works");
        let stash = repository.git(["rev-parse", "stash@{0}"]).expect("there is a stash").trim().to_owned();
        let base = repository.git(["rev-parse", "HEAD"]).expect("the head").trim().chars().take(8).collect::<String>();
        let mut window = open(repository).expect("the window opens");
        let named = window.repo.path(path).to_string_lossy().into_owned();

        // Act
        window.run(COMPARE, &[("path", &named), ("commit", &stash)]);
        let state = window.wait_state("comparison.active", |state| state.get("differenceCount").is_some_and(Value::is_number));

        // Assert
        assert_eq!(state["left"]["version"], json!(left.unwrap_or(&base)), "path: {path}, {state}");
        assert_eq!((&state["addedLineCount"], &state["removedLineCount"]), (&json!(added), &json!(0)), "path: {path}, {state}");
    }
}

/// Covers COMPARE-072 and GITSTASH-026: a double click on a file in the details of a stash compares it with the commit that the stash is based on, whose name
/// says nothing about parents.
#[test]
fn stash_file_when_double_clicked_should_be_compared_with_the_base_of_the_stash() {
    // Arrange
    let stash = Stash {
        id: COMMIT.to_owned(),
        subject: "On main: rounding".to_owned(),
        message: "rounding".to_owned(),
        branch: "main".to_owned(),
        date: "2026-12-21 09:29:03 +0200".to_owned(),
        timestamp: 0,
        place: "stash@{0}".to_owned(),
        base_commit: PARENT.to_owned(),
        file_count: 1,
    };
    let overrides =
        RepositorySnapshotOverrides { files: Override::Fixed(Vec::new()), stashes: Override::Fixed(vec![stash]), ..RepositorySnapshotOverrides::default() };
    let mut changes = ChangesWindow::with_snapshot(&snapshot_of(overrides)).expect("the window opens");
    let texts = [(PARENT, "a.txt", "one\n"), (COMMIT, "a.txt", "two\n")];
    add_commit(&changes, &[PARENT, OTHER_PARENT], vec![file("a.txt", ChangeKind::Modified, None)], &texts);
    changes.run("git.view-stash-changes", &[("stash", COMMIT)]);
    changes.git.window.run_until_parked();

    // Act
    changes.double_click("git-stash-files-row-0");
    changes.git.window.run_until_parked();

    // Assert
    let expected = (["a.txt (a1a2a3a4)", "a.txt (c1c2c3c4)"].map(str::to_owned), ["one\n", "two\n"].map(str::to_owned));
    assert_eq!(shown(&changes), Some(expected), "message bar: {}", changes.bar_text());
}

/// Covers COMPARE-072, COMPARE-104 and COMPARE-105: an agent compares the files of a commit in its folders. For one outside, and one that was outside before,
/// no text is read and nothing is shown.
#[test]
fn compare_with_previous_when_an_agent_compares_a_file_should_stay_in_its_folders() {
    let cases = [
        ("inside", file("Shop/inside.txt", ChangeKind::Modified, None), true),
        ("outside", file("Other/outside.txt", ChangeKind::Modified, None), false),
        ("moved in", file("Shop/moved-in.txt", ChangeKind::Renamed, Some("Other/secret.txt")), false),
    ];
    for (case, changed, is_open) in cases {
        // Arrange
        let changes = window_above_the_solution(Vec::new());
        let path = changed.path.to_text();
        let before = changed.old_path.as_ref().map_or_else(|| path.clone(), RepositoryPath::to_text);
        add_commit(&changes, &[PARENT], vec![changed], &[(PARENT, &before, "one\n"), (COMMIT, &path, "two\n")]);

        // Act
        let outcome = run_as_agent(&changes.git.shell, None, &[], COMPARE, &[("path", &path_in_repository(&path)), ("commit", COMMIT)]);

        // Assert
        assert_eq!(shown(&changes).is_some(), is_open, "case: {case}, {outcome:?}");
        assert_eq!(changes.git.shell.reader.committed_file_reads().is_empty(), !is_open, "case: {case}");
        if case == "outside" {
            assert_eq!(outcome, CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() });
        }
        assert!(!changes.bar_text().contains("secret"), "case: {case}, message bar: {}", changes.bar_text());
    }
}

/// Covers GITHISTORY-050 and COMPARE-100: a folder in the details of a commit collapses and expands with the command and with its arrow, in the window and in a
/// tab, and a folder that the commit does not have is answered with a message. Without details the command cannot run.
#[test]
fn toggle_commit_folder_when_run_should_collapse_and_expand_a_folder_that_is_there() {
    for is_in_a_tab in [false, true] {
        // Arrange
        let (mut window, commit) = window_with_two_files().expect("the window opens");
        let was_enabled = window.git.shell.is_enabled(TOGGLE_FOLDER);
        drop(window.run("git.show-commit-details", &[("commit", &commit)]));
        window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
        if is_in_a_tab {
            drop(window.run("git.open-commit-details-in-new-tab", &[]));
            window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
        }

        // Act
        let mut drawn = vec![window.is_drawn("git-commit-files-row-2")];
        let known = [(); 2].map(|()| {
            let outcome = window.run(TOGGLE_FOLDER, &[("path", "src")]);
            window.git.window.run_until_parked();
            drawn.push(window.is_drawn("git-commit-files-row-2"));
            outcome
        });
        window.click_at("git-commit-files-row-0-chevron");
        drawn.push(window.is_drawn("git-commit-files-row-2"));
        let unknown = ["nothing", "src/Order.cs", "sr"].map(|path| window.run(TOGGLE_FOLDER, &[("path", path)]));

        // Assert
        assert_eq!((was_enabled, known), (false, [CommandOutcome::Completed, CommandOutcome::Completed]), "in a tab: {is_in_a_tab}");
        assert_eq!(drawn, [true, false, true, false], "in a tab: {is_in_a_tab}");
        assert!(unknown.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "in a tab: {is_in_a_tab}, {unknown:?}");
    }
}

/// Covers COMPARE-104 and COMPARE-105: an agent collapses a folder that is open to it. A closed one it is refused with the same sentence whether or not the
/// commit has it, and nothing collapses.
#[test]
fn toggle_commit_folder_when_an_agent_runs_it_should_stay_in_its_folders() {
    // Arrange
    let repository = example_repository();
    repository.write("private/kept.txt", "kept\n").expect("the file can be written");
    repository.commit_file("src/Zone.cs", "zone\n").expect("git works");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("the head").trim().to_owned();
    let mut window = open(repository).expect("the window opens");
    let closed = ClosedFolder::new(window.repo.folder().join("private"), "This did not run. The folder is closed.");
    window.git.shell.context.update(|app| ClosedFolders::close(app, closed));
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    drop(window.wait_state("git.commit-files", |files| files["fileCount"] == json!(2)));
    let toggle = |shell: &GitShell, path: &str| run_as_agent(shell, None, &[], TOGGLE_FOLDER, &[("path", path)]);

    // Act
    let refused = ["private", "private/not-there"].map(|path| toggle(&window.git.shell, path));
    window.git.window.run_until_parked();
    let is_still_expanded = window.is_drawn("git-commit-files-row-3");
    let allowed = toggle(&window.git.shell, "src");
    window.git.window.run_until_parked();
    let missing = toggle(&window.git.shell, "not-there");

    // Assert
    let refusal = CommandOutcome::Failed { message: "This did not run. The folder is closed.".to_owned() };
    assert_eq!(refused, [refusal.clone(), refusal]);
    assert!(is_still_expanded, "nothing collapses");
    assert_eq!(end_of_command(&window.git.shell, &allowed), ("finished".to_owned(), None));
    let no_folder = "There is no such folder among the files of this commit.".to_owned();
    assert_eq!(end_of_command(&window.git.shell, &missing), ("failed".to_owned(), Some(no_folder)));
    assert!(!window.is_drawn("git-commit-files-row-3"), "the folder that is open to the agent collapses");
}

/// Opens the window over a repository of which Git cannot read the files of the commit before the newest one, and returns it with the id of that commit.
///
/// # Errors
///
/// Returns why that could not be set up.
fn window_with_an_unreadable_commit() -> Result<(RepositoryWindow, String), String> {
    let repository = example_repository();
    repository.commit_file("src/Lost.cs", "lost\n").map_err(|error| error.to_string())?;
    let [commit, tree] = ["HEAD", "HEAD^{tree}"].map(|name| repository.git(["rev-parse", name]).unwrap_or_default().trim().to_owned());
    repository.commit_file("src/Zone.cs", "zone\n").map_err(|error| error.to_string())?;
    let (folder, name) = tree.split_at_checked(2).ok_or("the commit has a tree")?;
    let object = repository.path(&format!(".git/objects/{folder}/{name}"));
    fs::rename(&object, object.with_extension("lost")).map_err(|error| error.to_string())?;
    Ok((open(repository)?, commit))
}

/// Covers GITHISTORY-050 and GITHISTORY-091: when the files of a commit cannot be read, the state, the details in the window and those in a tab say why. No
/// file can be chosen and no folder collapsed, and nothing is compared.
#[test]
fn commit_details_when_the_files_cannot_be_read_should_say_why_and_offer_nothing_else() {
    // Arrange
    let (mut window, commit) = window_with_an_unreadable_commit().expect("the window opens");
    let tab = format!("commit-details:0:{commit}");
    let tab_state = |documents: &Value| {
        let listed = documents["documents"].as_array().cloned().unwrap_or_default();
        listed.into_iter().find(|entry| entry["path"] == json!(tab)).map_or_default(|entry| entry["state"].clone())
    };

    // Act
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    let told = window.wait_state("git.commit-files", |files| files["commit"] == json!(commit) && files["isLoading"] == json!(false));
    let is_drawn_in_the_window = window.is_drawn("git-details-problem");
    let mut enabled = [CHOOSE, TOGGLE_FOLDER].map(|id| window.git.shell.is_enabled(id)).to_vec();
    drop(window.run("git.open-commit-details-in-new-tab", &[]));
    window.git.shell.wait_until("the tab says why", |shell| tab_state(&state(shell, "shell.documents"))["problem"].is_string());
    let documents = state(&window.git.shell, "shell.documents");
    let is_drawn_in_the_tab = window.is_drawn("git-commit-details-tab") && window.is_drawn("git-details-problem");
    enabled.extend([CHOOSE, TOGGLE_FOLDER].map(|id| window.git.shell.is_enabled(id)));

    // Assert
    assert_eq!((&told["isLoading"], &told["fileCount"]), (&json!(false), &json!(0)), "{told}");
    let problem = told["problem"].as_str().unwrap_or_default();
    let reason = problem.strip_prefix("The files of the commit could not be read. ").unwrap_or_default();
    assert!(!reason.is_empty(), "the reason is told: {told}");
    assert_eq!(tab_state(&documents)["problem"], told["problem"], "{documents}");
    assert!(is_drawn_in_the_window && is_drawn_in_the_tab, "in the window: {is_drawn_in_the_window}, in the tab: {is_drawn_in_the_tab}");
    assert_eq!(enabled, [false; 4]);
    assert_eq!(window.git.state("comparison.active"), Value::Null);
}

/// Covers GITHISTORY-050: a file in the tab with the details of a commit has the context menu that it has in the window, for the tab's own commit. A folder has
/// none, and Escape closes it.
#[test]
fn commit_details_tab_when_a_file_is_right_clicked_should_show_the_menu_of_the_window() {
    // Arrange
    let (mut window, commit) = window_with_two_files().expect("the window opens");
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
    let [in_the_window, of_new_in_the_window] = ["git-commit-files-row-1", "git-commit-files-row-2"].map(|row| {
        window.right_click(row);
        let menu = window.context_menu();
        window.press("escape");
        menu
    });
    drop(window.run("git.open-commit-details-in-new-tab", &[]));
    window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
    let menu_of_the_tab = |shown: &RepositoryWindow| {
        let documents = shown.git.state("shell.documents");
        let listed = documents["documents"].as_array().cloned().unwrap_or_default();
        listed.into_iter().find(|entry| entry["isActive"] == json!(true)).map_or_default(|entry| entry["state"]["contextMenu"].clone())
    };

    // Act
    window.right_click("git-commit-files-row-0");
    let on_a_folder = (menu_of_the_tab(&window), window.is_drawn("menu-0"));
    window.right_click("git-commit-files-row-2");
    let on_a_new_file = menu_of_the_tab(&window);
    window.press("escape");
    window.right_click("git-commit-files-row-1");
    let on_a_file = (menu_of_the_tab(&window), window.is_drawn("menu-0"));
    window.press("escape");
    let after_escape = (menu_of_the_tab(&window), window.is_drawn("menu-0"));
    window.right_click("git-commit-files-row-1");
    let index = in_the_window.iter().position(|row| row["command"] == json!(COMPARE)).expect("the menu has the row");
    let is_clicked = window.click(format!("menu-0-row-{index}").leak());
    wait_for_tab(&window);
    let compared = window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));

    // Assert
    assert!(!in_the_window.is_empty(), "the window shows its menu");
    assert_eq!(on_a_folder, (json!([]), false));
    assert_eq!(on_a_file, (Value::Array(in_the_window), true));
    let of_new = of_new_in_the_window.iter().find(|row| row["command"] == json!(COMPARE));
    assert_eq!(of_new.map(|row| row["isEnabled"].clone()), Some(json!(false)), "the file begins with this commit");
    assert_eq!(on_a_new_file, Value::Array(of_new_in_the_window));
    assert_eq!(after_escape, (json!([]), false));
    assert!(is_clicked, "the row is drawn");
    assert_eq!(compared["right"]["version"].as_str(), commit.get(..8), "{compared}");
}

/// Covers GITHISTORY-050, GITHISTORY-091 and COMPARE-105: why the files of a commit cannot be read can hold paths, so an agent reads in both states only that
/// it is so, and a person reads the reason.
#[test]
fn commit_details_when_the_files_cannot_be_read_should_tell_an_agent_no_reason() {
    // Arrange
    let (mut window, commit) = window_with_an_unreadable_commit().expect("the window opens");
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    drop(window.wait_state("git.commit-files", |files| files["commit"] == json!(commit) && files["isLoading"] == json!(false)));
    drop(window.run("git.open-commit-details-in-new-tab", &[]));
    window.git.shell.wait_until("the tab says why", |shell| state(shell, "shell.documents").to_string().contains("could not be read. "));

    // Act
    let read = |name: &str| {
        let agent = CommandOrigin::Agent(None);
        window.git.shell.context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| StateRegistry::read(agent_app, name))).unwrap_or_default()
    };
    let (files, documents) = (read("git.commit-files"), read("shell.documents"));

    // Assert
    let sentence = json!("The files of the commit could not be read.");
    let listed = documents["documents"].as_array().cloned().unwrap_or_default();
    let of_the_tab = listed.into_iter().find(|entry| entry["isActive"] == json!(true)).map_or_default(|entry| entry["state"]["problem"].clone());
    assert_eq!((&files["problem"], &of_the_tab), (&sentence, &sentence), "{files}, {documents}");
}

/// Opens the details of the commit of [`window_with_two_files`], in a tab when `is_in_a_tab` holds, and clicks its lower file, which gives the tree the keys.
///
/// # Errors
///
/// Returns why the window could not be set up.
fn details_with_the_keys(is_in_a_tab: bool) -> Result<RepositoryWindow, String> {
    let (mut window, commit) = window_with_two_files()?;
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
    if is_in_a_tab {
        drop(window.run("git.open-commit-details-in-new-tab", &[]));
        window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
    }
    window.click_at("git-commit-files-row-2");
    window.wait_state("comparison.active", |state| is_comparison_of(state, "Zone.cs"));
    Ok(window)
}

/// Covers GITHISTORY-050 and COMPARE-100: the tree of the files takes the keys as those of the Git Changes window do, in the window and in a tab. Reaching a
/// file shows its comparison, Left and Right collapse and expand a folder, and Enter opens the comparison of a file.
#[test]
fn commit_details_tree_when_keys_are_pressed_should_move_collapse_and_open() {
    for is_in_a_tab in [false, true] {
        // Arrange
        let mut window = details_with_the_keys(is_in_a_tab).expect("the details are shown");
        let steps = [
            ("up", "Order.cs", true),
            ("end", "Zone.cs", true),
            ("home down", "Order.cs", true),
            ("pagedown", "Zone.cs", true),
            ("pageup down", "Order.cs", true),
            ("left left", "Order.cs", false),
            ("right", "Order.cs", true),
            ("right down", "Zone.cs", true),
            ("home enter", "Zone.cs", false),
            ("enter", "Zone.cs", true),
            ("down", "Order.cs", true),
        ];

        for (index, (keys, name, is_expanded)) in steps.into_iter().enumerate() {
            // Act
            window.press(keys);

            // Assert
            window.wait_state("comparison.active", |state| is_comparison_of(state, name));
            assert_eq!(window.is_drawn("git-commit-files-row-2"), is_expanded, "in a tab: {is_in_a_tab}, step {index}: {keys}");
        }
        window.press("enter");
        wait_for_tab(&window);
        let opened = window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
        assert!(is_comparison_of(&opened, "Order.cs"), "in a tab: {is_in_a_tab}: {opened}");
    }
}

/// Covers GITHISTORY-050: the menu key and Shift+F10 open the context menu of the selected file, the one of a right click.
#[test]
fn commit_details_tree_when_the_menu_key_is_pressed_should_open_the_menu_of_the_file() {
    for is_in_a_tab in [false, true] {
        for key in ["shift-f10", "menu"] {
            // Arrange
            let mut window = details_with_the_keys(is_in_a_tab).expect("the details are shown");
            let was_drawn = window.is_drawn("menu-0");

            // Act
            window.press(key);

            // Assert
            let documents = window.git.state("shell.documents");
            let rows = if is_in_a_tab { documents.to_string() } else { json!(window.context_menu()).to_string() };
            assert_eq!((was_drawn, window.is_drawn("menu-0")), (false, true), "in a tab: {is_in_a_tab}, {key}");
            assert!(rows.contains(COMPARE), "in a tab: {is_in_a_tab}, {key}: {rows}");
        }
    }
}

/// Covers COMPARE-089: with a line the caret goes to that line of the commit's version and not to the first difference; one behind the end is the last one. A
/// file that was renamed is compared with the version under its path before. The tab that is open goes to another line too.
#[test]
fn compare_with_previous_when_a_line_is_given_should_put_the_caret_there() {
    // Arrange
    let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");
    changes.git.shell.context.update(register_text_editor).expect("nothing else has registered it");
    let texts = [(PARENT, "src/Old.cs", "one\ntwo\nthree\nfour"), (COMMIT, "src/Cart.cs", "ONE\ntwo\nthree\nfour")];
    add_commit(&changes, &[PARENT], vec![file("src/Cart.cs", ChangeKind::Renamed, Some("src/Old.cs"))], &texts);
    let path = work_path("src/Cart.cs").to_string_lossy().into_owned();
    let mut told = Vec::new();

    for line in ["3", "99", "2"] {
        // Act
        let outcome = changes.run(COMPARE, &[("path", &path), ("commit", COMMIT), ("line", line)]);
        changes.git.window.run_until_parked();
        assert_eq!(outcome, CommandOutcome::Completed, "line: {line}");
        told.push(state(&changes.git.shell, "comparison.active")["right"]["caret"]["line"].clone());
    }

    // Assert
    assert_eq!(told, [json!(3), json!(4), json!(2)]);
    assert_eq!(shown(&changes).map(|(names, _)| names), Some(["Old.cs (a1a2a3a4)".to_owned(), "Cart.cs (c1c2c3c4)".to_owned()]));
}

/// Covers COMPARE-089: what is no line from 1 on is refused.
#[test]
fn compare_with_previous_when_the_line_is_none_should_refuse() {
    for line in ["0", "-1", "last"] {
        // Arrange
        let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");
        add_commit(&changes, &[PARENT], vec![file("src/Cart.cs", ChangeKind::Modified, None)], &[]);

        // Act
        let outcome = changes.run(COMPARE, &[("path", &work_path("src/Cart.cs").to_string_lossy()), ("commit", COMMIT), ("line", line)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("counted from 1")), "line: {line}: {outcome:?}");
    }
}

/// Covers COMPARE-089 and GITHISTORY-050: the menu of a commit's file has nothing to compare for one that begins with the commit.
#[test]
fn commit_details_when_the_file_begins_with_the_commit_should_disable_comparing() {
    // Arrange
    let (mut window, commit) = window_with_two_files().expect("the window opens");
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    window.wait_state("comparison.active", |state| is_comparison_of(state, "Order.cs"));
    let mut told = Vec::new();

    // Act
    for row in ["git-commit-files-row-1", "git-commit-files-row-2"] {
        window.right_click(row);
        told.push(window.context_menu().into_iter().find(|item| item["command"] == json!(COMPARE)).map(|item| item["isEnabled"].clone()));
        window.press("escape");
    }

    // Assert
    assert_eq!(told, [Some(json!(true)), Some(json!(false))], "Order.cs was changed, and Zone.cs is new");
}

/// Opens the details of a commit that changes `Alpha.cs` and `Zone.cs` in a tab, and then shows another repository. Returns the window and the commit.
///
/// # Errors
///
/// Returns why that could not be set up.
fn details_beside_another_repository() -> Result<(RepositoryWindow, String, TestRepository), String> {
    let told = |error: io::Error| error.to_string();
    let (repository, other) = (TestRepository::new().map_err(told)?, TestRepository::new().map_err(told)?);
    other.commit_file("Other.cs", "other\n").map_err(told)?;
    for name in ["Alpha.cs", "Zone.cs"] {
        repository.write(name, "before\n").map_err(told)?;
    }
    repository.commit_file("Start.cs", "start\n").map_err(told)?;
    repository.write("Alpha.cs", "alpha\n").map_err(told)?;
    repository.commit_file("Zone.cs", "zone\n").map_err(told)?;
    let commit = repository.git(["rev-parse", "HEAD"]).map_err(told)?.trim().to_owned();
    let (first, second) = (repository.folder(), other.folder());
    let mut window = open(repository)?;
    for folder in [&second, &first] {
        window.git.shell.open_solution(folder);
        window.git.shell.finish_reading();
    }
    window.show_repository()?;
    drop(window.run("git.open-commit-details-in-new-tab", &[("commit", &commit)]));
    window.wait_state("comparison.active", |state| is_comparison_of(state, "Alpha.cs"));
    let switched = window.run("git.switch-repository", &[("path", &second.to_string_lossy())]);
    window.git.shell.finish_reading();
    if switched == CommandOutcome::Completed { Ok((window, commit, other)) } else { Err(format!("{switched:?}")) }
}

/// Covers COMPARE-072 and GITHISTORY-050: the menu of a file in the details of a commit compares it in the repository of the commit when another one is shown
/// by then, and does not offer what is about the repository that is shown.
#[test]
fn commit_details_tab_when_another_repository_is_shown_should_offer_to_compare_the_file_of_the_commit() {
    // Arrange
    let (mut window, commit, _other) = details_beside_another_repository().expect("the details are shown");
    window.right_click("git-commit-files-row-1");
    let documents = window.git.state("shell.documents");
    let listed = documents["documents"].as_array().cloned().unwrap_or_default();
    let active = listed.into_iter().find(|entry| entry["isActive"] == json!(true)).unwrap_or_default();
    let menu = active["state"]["contextMenu"].as_array().cloned().unwrap_or_default();
    let index = menu.iter().position(|row| row["command"] == json!(COMPARE)).expect("the menu has the row");

    // Act
    let is_clicked = window.click(format!("menu-0-row-{index}").leak());
    let compared = window.wait_state("comparison.active", |state| is_comparison_of(state, "Zone.cs"));

    // Assert
    let enabled: Vec<bool> = menu.iter().map(|row| row["isEnabled"] == json!(true)).collect();
    assert_eq!(enabled, [false, false, true, false], "{menu:?}");
    assert!(is_clicked, "the row is drawn");
    assert_eq!(compared["right"]["version"].as_str(), commit.get(..8), "{compared}");
}

/// Returns how many rows the files in the details have, as far as these are five at most.
fn rows_of_files(window: &mut RepositoryWindow) -> usize {
    let selectors = ["git-commit-files-row-0", "git-commit-files-row-1", "git-commit-files-row-2", "git-commit-files-row-3", "git-commit-files-row-4"];
    selectors.into_iter().take_while(|selector| window.is_drawn(selector)).count()
}

/// Covers GITHISTORY-050, GITCHANGES-046, GITCHANGES-080 and GITCHANGES-081: the files in the details of a commit are a tree with joined folders, or a list
/// that can be sorted, by the setting of the Git Changes window.
#[test]
fn commit_details_when_the_setting_changes_should_show_a_tree_with_joined_folders_or_a_list() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Start.cs", "start\n").expect("git works");
    repository.write("outer/inner/One.cs", "one\n").expect("the file can be written");
    repository.commit_file("outer/inner/Two.cs", "two\n").expect("git works");
    let commit = repository.git(["rev-parse", "HEAD"]).expect("the head").trim().to_owned();
    let mut window = open(repository).expect("the window opens");
    window.show_repository().expect("the history is read");
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    window.wait_state("comparison.active", |state| is_comparison_of(state, "One.cs"));
    let as_tree = rows_of_files(&mut window);
    let set_list = |shown: &RepositoryWindow, is_on: bool| {
        shown.git.shell.context.update(|app| SettingsRegistry::set(app, &CHANGES_LIST_VIEW, is_on));
        shown.git.shell.context.run_until_parked();
    };

    // Act
    let of_inner_name = window.run(TOGGLE_FOLDER, &[("path", "outer")]);
    let collapsed = rows_of_files(&mut window);
    drop(window.run(TOGGLE_FOLDER, &[("path", "outer/inner")]));
    let expanded = rows_of_files(&mut window);
    let sorted_as_tree = window.run("git.sort-compared-files", &[("column", "name")]);
    set_list(&window, true);
    let as_list = rows_of_files(&mut window);
    let in_list = window.run(TOGGLE_FOLDER, &[("path", "outer")]);
    let sorted = [window.run("git.sort-compared-files", &[("column", "name")]), window.run("git.sort-compared-files", &[("column", "name")])];
    window.click("git-commit-files-row-0");
    let topmost = window.wait_state("comparison.active", |state| is_comparison_of(state, "Two.cs"));

    // Assert
    assert_eq!((as_tree, collapsed, expanded, as_list), (3, 1, 3, 2), "one row for both folders, and none in a list");
    assert_eq!(of_inner_name, CommandOutcome::Completed);
    assert_ne!(sorted_as_tree, CommandOutcome::Completed, "a tree has no columns to sort by");
    assert!(matches!(in_list, CommandOutcome::Failed { .. }), "a list has no folders: {in_list:?}");
    assert_eq!(sorted, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(is_comparison_of(&topmost, "Two.cs"), "the order is turned around: {topmost}");
}
