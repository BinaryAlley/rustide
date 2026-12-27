//! Integration tests for the right part of the tab with the details of a commit, in its own repository and while a copy of it is shown
//! (specs/git/git-repository-window.md, GITHISTORY-050 and GITHISTORY-051; specs/git/shared-behavior.md, GITBASE-104).

use rustide_commands::CommandOutcome;
use rustide_editor_view::register_text_editor;
use rustide_git::{COMMIT, fixtures::TestRepository};
use rustide_user_interface::{DISCARD_UNSAVED_WORK, active_document};
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
    git_shell::GitShell,
    repository_window::{RepositoryWindow, example_repository},
};

/// The command that opens the details of a commit in a tab.
const OPEN_DETAILS: &str = "git.open-commit-details-in-new-tab";

/// Returns the id of the commit that `name` stands for in `repository`.
#[expect(clippy::expect_used, reason = "a test helper: without what it reads the test cannot go on")]
fn id_of(repository: &TestRepository, name: &str) -> String {
    repository.git(["rev-parse", name]).expect("the commit is there").trim().to_owned()
}

/// Returns the commits, the tags and the changes of the working folder of `repository`, which stay the same when nothing was done in it.
fn everything_in(repository: &TestRepository) -> [String; 3] {
    [&["log", "--all", "--format=%H %D"][..], &["tag"], &["status", "--porcelain"]]
        .map(|arguments| repository.git(arguments.iter().copied()).unwrap_or_default())
}

/// Returns a repository of its own with the commits of `main` of `repository`.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn copy_of(repository: &TestRepository) -> TestRepository {
    let copy = TestRepository::new().expect("a repository can be made");
    copy.git(["fetch", "--quiet", &repository.folder().to_string_lossy(), "main"]).expect("the commits can be copied");
    copy.git(["reset", "--quiet", "--hard", "FETCH_HEAD"]).expect("git works");
    copy
}

/// Returns the state of the active tab.
fn active_state(shell: &GitShell) -> Value {
    shell.context.read(|app| active_document(app).map(|entry| entry.state(app))).unwrap_or_default()
}

/// Returns a window over `repository` in which the details of the last commit are open in a tab, with their files read.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn window_with_tab(repository: TestRepository) -> RepositoryWindow {
    let commit = id_of(&repository, "HEAD");
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("nothing else has registered it");
    drop(window.run(OPEN_DETAILS, &[("commit", &commit)]));
    window.git.shell.wait_until("the files are read", |shell| active_state(shell).get("fileCount") == Some(&json!(1)));
    window.git.window.run_until_parked();
    window
}

/// Shows the repository `other` in `window`, as opening a solution there does. The tabs stay open.
fn show(window: &mut RepositoryWindow, other: &TestRepository) {
    window.git.shell.open_solution(&other.folder());
    window.git.shell.finish_reading();
    window.git.window.run_until_parked();
}

/// Returns the labels of `rows` with whether each can be chosen.
fn offered(rows: &Value) -> Vec<(String, bool)> {
    let rows = rows.as_array().map_or_default(Vec::as_slice);
    rows.iter().filter_map(|row| Some((row["label"].as_str()?.to_owned(), row["isEnabled"] == json!(true)))).collect()
}

/// Covers GITHISTORY-050: the tab has the right part of the details in the window, with all its lines and links.
#[test]
fn open_commit_details_in_new_tab_when_the_commit_has_a_tag_should_draw_every_line_of_the_details() {
    // Arrange
    let repository = example_repository();
    repository.git(["tag", "v1"]).expect("the tag can be made");

    // Act
    let mut window = window_with_tab(repository);

    // Assert
    let parts = [
        "git-commit-details-tab",
        "git-details-id",
        "git-details-revert",
        "git-details-reset",
        "git-details-more",
        "git-details-tag-v1",
        "git-details-message",
        "git-details-edit-message",
        "git-details-author",
        "git-details-changes-title",
        "git-details-changes-more",
        "git-details-changes-tree",
    ];
    let missing: Vec<&str> = parts.into_iter().filter(|part| !window.is_drawn(part)).collect();
    assert_eq!(missing, Vec::<&str>::new());
    let told = active_state(&window.git.shell);
    let expected = json!([["v1"], true, true, true, false]);
    assert_eq!(json!([told["tags"], told["canRevert"], told["canReset"], told["canAmend"], told["isEditingMessage"]]), expected, "{told}");
}

/// Covers GITHISTORY-050: the menus of the right part open in the tab, for its commit.
#[test]
fn click_when_on_the_menus_of_the_tab_should_open_the_rows_of_the_details() {
    let cases = [
        ("git-details-reset", vec![("Reset and Keep Changes (--mixed)", true), ("Reset and Delete Changes (--hard)", true)]),
        (
            "git-details-more",
            vec![("New Tag...", true), ("Cherry-Pick", false), ("Copy Commit ID", true), ("Copy Commit Details", true), ("Go to Parent", true)],
        ),
    ];
    let mut window = window_with_tab(example_repository());
    for (selector, expected) in cases {
        // Act
        window.click_at(selector);

        // Assert
        let rows = active_state(&window.git.shell)["contextMenu"].clone();
        let expected: Vec<(String, bool)> = expected.into_iter().map(|(label, is_enabled)| (label.to_owned(), is_enabled)).collect();
        assert_eq!(offered(&rows), expected, "{selector}: {rows}");
        window.press("escape");
    }
}

/// Covers GITHISTORY-050: Revert in the tab asks and then reverts the commit in the repository of the tab, which is shown.
#[test]
fn click_when_on_revert_in_the_tab_should_revert_the_commit() {
    // Arrange
    let mut window = window_with_tab(example_repository());
    let before = window.log();

    // Act
    window.click_at("git-details-revert");
    window.wait_question("git.revert-commit");
    drop(window.answer("revert"));
    window.git.shell.finish_reading();

    // Assert
    assert_eq!(window.log().get(1..), Some(before.as_slice()), "one commit was added");
}

/// Covers GITHISTORY-051: the message of the newest commit is edited in the tab, and the details in the window do not follow.
#[test]
fn edit_commit_message_when_the_tab_is_active_should_edit_and_amend_in_the_tab() {
    // Arrange
    let mut window = window_with_tab(example_repository());
    window.click_at("git-details-edit-message");
    let editing = active_state(&window.git.shell);
    let in_window = window.state()["details"].clone();

    // Act
    window.click_at("git-details-message");
    window.press("ctrl-a");
    window.type_text("Say it better");
    window.click_at("git-details-amend");
    window.git.shell.finish_reading();

    // Assert
    assert_eq!((&editing["isEditingMessage"], &in_window), (&json!(true), &Value::Null), "{editing}");
    assert!(window.log().first().is_some_and(|newest| newest.ends_with("Say it better")), "{:?}", window.log());
}

/// Covers GITBASE-104 and GITHISTORY-050: while a copy with the same commit is shown, nothing in the tab that changes a repository can be used, and a click
/// does nothing in either.
#[test]
fn tab_when_a_copy_with_the_commit_is_shown_should_disable_what_changes_the_repository() {
    // Arrange
    let repository = example_repository();
    repository.git(["tag", "v1"]).expect("the tag can be made");
    let copy = copy_of(&repository);
    let mut window = window_with_tab(repository);
    let before = [everything_in(&window.repo), everything_in(&copy)];

    // Act
    show(&mut window, &copy);
    window.click_at("git-details-revert");
    let after_revert = window.question()["id"].clone();
    window.click_at("git-details-reset");
    let after_reset = active_state(&window.git.shell)["contextMenu"].clone();
    window.click_at("git-details-edit-message");
    let told = active_state(&window.git.shell);
    window.click_at("git-details-more");

    // Assert
    assert_eq!((after_revert, after_reset), (Value::Null, json!([])));
    let expected = json!([["v1"], false, false, false, false]);
    assert_eq!(json!([told["tags"], told["canRevert"], told["canReset"], told["canAmend"], told["isEditingMessage"]]), expected, "{told}");
    let rows = active_state(&window.git.shell)["contextMenu"].clone();
    let labels = [("New Tag...", false), ("Cherry-Pick", false), ("Copy Commit ID", true), ("Copy Commit Details", true), ("Go to Parent", true)];
    assert_eq!(offered(&rows), labels.map(|(label, is_enabled)| (label.to_owned(), is_enabled)), "{rows}");
    assert_eq!([everything_in(&window.repo), everything_in(&copy)], before);
}

/// Covers GITBASE-104: a command that names the commit of the tab is refused while a copy with that commit is shown, for a person and for an agent with the
/// permission, and changes neither repository.
#[test]
fn commands_on_the_commit_of_the_tab_when_a_copy_is_shown_should_change_neither_repository() {
    // Arrange
    let repository = example_repository();
    let copy = copy_of(&repository);
    let commit = id_of(&repository, "HEAD");
    let (short, loud) = (commit.chars().take(8).collect::<String>(), commit.to_uppercase());
    let mut window = window_with_tab(repository);
    show(&mut window, &copy);
    let before = [everything_in(&window.repo), everything_in(&copy)];
    for named in [commit.as_str(), &short, &loud] {
        let cases: [(&'static str, &[(&str, &str)]); 8] = [
            ("git.revert-commit", &[("commit", named)]),
            ("git.reset-branch", &[("commit", named), ("mode", "keep-changes")]),
            ("git.reset-branch", &[("commit", named), ("mode", "delete-changes")]),
            ("git.cherry-pick-commit", &[("commit", named)]),
            ("git.checkout-commit", &[("commit", named)]),
            ("git.new-tag", &[("commit", named), ("tag", "wrong")]),
            ("git.amend-commit-message", &[("commit", named), ("message", "wrong")]),
            ("git.edit-commit-message", &[("commit", named)]),
        ];
        for (command, arguments) in cases {
            // Act
            let of_person = window.run(command, arguments);
            let of_agent = run_as_agent(&window.git.shell, None, &[COMMIT.name, DISCARD_UNSAVED_WORK.name], command, arguments);
            window.git.shell.finish_reading();

            // Assert
            let are_refused = [&of_person, &of_agent].map(|outcome| matches!(outcome, CommandOutcome::Failed { .. }));
            assert_eq!(are_refused, [true, true], "{command} {named}: {of_person:?}, {of_agent:?}");
            assert_eq!(window.question()["id"], Value::Null, "{command} {named}");
            assert_eq!([everything_in(&window.repo), everything_in(&copy)], before, "{command} {named}");
        }
    }
}

/// Covers GITBASE-104: a question that was asked for the commit of the tab does nothing in either repository when a copy is shown before it is answered,
/// whether a person or an agent caused it and answers it.
#[test]
fn answer_when_a_copy_is_shown_since_the_question_should_change_neither_repository() {
    let cases = [
        ("git.revert-commit", "keep-changes", "git.revert-commit", "revert"),
        ("git.reset-branch", "keep-changes", "git.reset-keep-changes", "reset"),
        ("git.reset-branch", "delete-changes", "git.reset-delete-changes", "reset"),
    ];
    for (command, mode, kind, answer) in cases {
        for is_agent in [false, true] {
            // Arrange
            let repository = example_repository();
            let (copy, commit) = (copy_of(&repository), id_of(&repository, "HEAD~1"));
            let mut window = window_with_tab(repository);
            drop(window.run(OPEN_DETAILS, &[("commit", &commit)]));
            window.git.shell.wait_until("the details are open", |shell| active_state(shell)["commit"] == json!(commit));
            let before = [everything_in(&window.repo), everything_in(&copy)];
            let permissions = [COMMIT.name, DISCARD_UNSAVED_WORK.name];
            let run = |of: &mut RepositoryWindow, id: &'static str, arguments: &[(&str, &str)]| {
                if is_agent { run_as_agent(&of.git.shell, None, &permissions, id, arguments) } else { of.run(id, arguments) }
            };
            let arguments = [("commit", commit.as_str()), ("mode", mode)];
            let asked = run(&mut window, command, if command == "git.revert-commit" { &arguments[..1] } else { &arguments });
            let question = window.wait_question(kind);
            show(&mut window, &copy);

            // Act
            let answered = run(&mut window, "window.answer-question", &[("question", &question["id"].to_string()), ("answer", answer)]);
            window.git.shell.finish_reading();

            // Assert
            assert_eq!(question["kind"], json!(kind), "{command}, agent: {is_agent}: {asked:?}");
            assert_eq!([everything_in(&window.repo), everything_in(&copy)], before, "{kind}, agent: {is_agent}: {answered:?}");
        }
    }
}

/// Covers GITBASE-104: the New Tag dialog of the tab makes no tag in a copy that is shown before it is confirmed.
#[test]
fn confirm_new_tag_when_a_copy_is_shown_since_the_dialog_opened_should_make_no_tag() {
    // Arrange
    let repository = example_repository();
    let copy = copy_of(&repository);
    let mut window = window_with_tab(repository);
    let opened = window.run("git.show-new-tag-dialog", &[]);
    drop(window.run("git.set-new-tag-name", &[("name", "wrong")]));
    let before = [everything_in(&window.repo), everything_in(&copy)];
    show(&mut window, &copy);
    // With another tab in front the commit of the dialog is no longer that of the active tab.
    drop(window.run("view.git-repository", &[]));

    // Act
    let outcome = window.run("git.confirm-new-tag", &[]);
    window.git.shell.finish_reading();

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!([everything_in(&window.repo), everything_in(&copy)], before);
}

/// Covers GITHISTORY-050 and GITBASE-104: a message that is being edited in the tab is kept while a copy is shown, and cannot be saved there.
#[test]
fn click_when_on_amend_while_a_copy_is_shown_should_keep_the_edited_message() {
    // Arrange
    let repository = example_repository();
    let copy = copy_of(&repository);
    let mut window = window_with_tab(repository);
    window.click_at("git-details-edit-message");
    window.click_at("git-details-message");
    window.press("ctrl-a");
    window.type_text("Say it better");
    let before = [everything_in(&window.repo), everything_in(&copy)];
    show(&mut window, &copy);

    // Act
    window.click_at("git-details-amend");
    window.git.shell.finish_reading();

    // Assert
    let told = active_state(&window.git.shell);
    assert_eq!((&told["isEditingMessage"], &told["editedMessage"]), (&json!(true), &json!("Say it better")), "{told}");
    assert_eq!([everything_in(&window.repo), everything_in(&copy)], before);
}

/// Covers GITHISTORY-050 and GITBASE-104: what only reads goes on in the tab while a repository without its commit is shown. The commit is copied, and "Go to
/// Parent" opens the parent from the repository of the tab.
#[test]
fn go_to_parent_when_another_repository_is_shown_should_open_the_parent_in_a_tab_of_the_same_repository() {
    // Arrange
    let (repository, other) = (example_repository(), TestRepository::new().expect("a repository can be made"));
    other.commit_file("other.txt", "other\n").expect("the file can be committed");
    let (commit, parent) = (id_of(&repository, "HEAD"), id_of(&repository, "HEAD~1"));
    let mut window = window_with_tab(repository);
    show(&mut window, &other);
    let copied = window.run("git.copy-commit-id", &[]);
    let clipboard = window.git.shell.context.update(|app| app.read_from_clipboard().and_then(|item| item.text()));
    let can_go = [window.git.shell.is_enabled("git.go-to-parent"), window.git.shell.is_enabled("git.go-to-child")];

    // Act
    drop(window.run("git.go-to-parent", &[]));
    window.git.shell.wait_until("the parent is there", |shell| {
        let told = active_state(shell);
        told["commit"] == json!(parent) && told["fileCount"] == json!(1)
    });

    // Assert
    assert_eq!((copied, clipboard, can_go), (CommandOutcome::Completed, Some(commit), [true, false]));
    assert_eq!(active_state(&window.git.shell)["problem"], Value::Null);
}

/// Covers GITHISTORY-050: the details in the window close when another repository is shown, also a copy with the same commit.
#[test]
fn details_in_the_window_when_a_copy_is_shown_should_close() {
    // Arrange
    let repository = example_repository();
    let (copy, commit) = (copy_of(&repository), id_of(&repository, "HEAD"));
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    let before = window.wait_until(|state| state["details"]["commit"] == json!(commit));

    // Act
    show(&mut window, &copy);

    // Assert
    let after = window.wait_history(|state| state["commitCount"] == json!(3));
    assert_eq!((&before["details"]["commit"], &after["details"]), (&json!(commit), &Value::Null), "{after}");
    assert!(!window.is_drawn("git-commit-details"));
}
