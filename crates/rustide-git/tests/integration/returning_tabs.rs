//! Integration tests for the comparisons and the details of commits that come back with their solution (specs/editor/comparison.md, COMPARE-016).

use std::path::Path;

use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_git::{ChangeKind, ChangeSection, CommitFile, CommitPerson, HistoryCommit, IndexStage, RepositoryPath, fixtures::TestRepository};
use rustide_user_interface::{ClosedFolder, ClosedFolders, CommandDispatcher, StateRegistry, active_document, show_returning_tab};
use rustide_workspace::TabWords;
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
    branches_support::shell_with_repository,
    changes_window::{ChangesWindow, in_conflict, modified, staged},
    compare_staged::{last_commit, shown},
    compared_commits::repository_with_parted_branches,
    compared_commits_tab::state,
    git_shell::{GitShell, changed, field, work_folder, work_path},
};

/// The commit whose files are compared.
const COMMIT: &str = "c1c2c3c4c5c6c7c8c9c0c1c2c3c4c5c6c7c8c9c0";

/// Its parent.
const PARENT: &str = "a1a2a3a4a5a6a7a8a9a0a1a2a3a4a5a6a7a8a9a0";

/// The title of a tab as a person reads it, and what the well keeps it as.
type Tab = (String, String);

/// Returns the active tab of `shell`.
fn active_tab(shell: &GitShell) -> Option<Tab> {
    shell.context.read(|app| active_document(app).map(|entry| (entry.title(app).to_string(), entry.path().to_string_lossy().into_owned())))
}

/// Closes the active tab of `shell` and returns it with its words.
fn close_active(shell: &GitShell) -> Option<(Tab, TabWords)> {
    let tab = active_tab(shell)?;
    let words = shell.context.read(|app| active_document(app)?.words(app));
    let closed = shell.context.update(|app| shell.documents.update(app, |well, context| well.close(Path::new(&tab.1), context)));
    shell.context.run_until_parked();
    closed.ok()?;
    Some((tab, words?))
}

/// Brings back the tab of `words` in `shell`, shows it, and returns whether there is one.
fn bring_back(shell: &GitShell, words: &TabWords) -> bool {
    let is_there = shell.context.update(|app| show_returning_tab(words.clone(), app));
    shell.context.run_until_parked();
    is_there
}

/// Returns why the active tab of `shell` was not opened.
fn problem(shell: &GitShell) -> String {
    let state = shell.context.read(|app| active_document(app).map(|entry| entry.state(app))).unwrap_or_default();
    state.get("problem").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Opens the window with changes to `src/Cart.cs` in both sections, its versions, and the commit [`COMMIT`] that changed it.
///
/// # Errors
///
/// Returns why the window could not be opened.
fn window() -> Result<ChangesWindow, String> {
    let changes = ChangesWindow::with_files(vec![staged("src/Cart.cs"), modified("src/Cart.cs")])?;
    changes.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    let reader = &changes.git.shell.reader;
    let person = CommitPerson { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned() };
    reader.add_commit(HistoryCommit {
        id: COMMIT.to_owned(),
        parents: vec![PARENT.to_owned()],
        message: "change".to_owned(),
        author: person.clone(),
        committer: person,
        author_date: String::new(),
        committer_date: String::new(),
        is_outgoing: false,
        is_incoming: false,
    });
    reader.answer_commit_files(
        COMMIT,
        vec![CommitFile { path: RepositoryPath::from_bytes(b"src/Cart.cs".to_vec()), old_path: None, kind: ChangeKind::Modified }],
    );
    let head = last_commit(&changes);
    for (revision, text) in [(head.as_str(), "committed\n"), (IndexStage::Staged.name(), "staged\n"), (COMMIT, "new\n"), (PARENT, "old\n")] {
        reader.answer_committed_file(revision, "src/Cart.cs", Some(text));
    }
    Ok(changes)
}

/// Compares `src/Cart.cs` in `changes` with the command `id` and `arguments`.
fn compare(changes: &mut ChangesWindow, id: &'static str, arguments: &[(&str, &str)]) {
    let path = work_path("src/Cart.cs").to_string_lossy().into_owned();
    let all: Vec<(&str, &str)> = [("path", path.as_str())].into_iter().chain(arguments.iter().copied()).collect();
    assert_eq!(changes.run(id, &all), CommandOutcome::Completed);
    changes.git.window.run_until_parked();
}

/// Covers COMPARE-016 for a file with the last commit, from the sections Staged Changes and Changes, and of a commit with the version before.
#[test]
fn words_when_a_file_is_compared_with_a_version_should_open_the_same_comparison_again() {
    let cases: [(&str, &[(&str, &str)]); 4] = [
        ("git.compare-with-unmodified", &[]),
        ("git.compare-with-unmodified", &[("section", "staged")]),
        ("git.compare-with-unmodified", &[("section", "changes")]),
        ("git.compare-with-previous", &[("commit", COMMIT)]),
    ];
    for (id, arguments) in cases {
        // Arrange
        let mut changes = window().expect("the window opens");
        compare(&mut changes, id, arguments);
        let before = shown(&changes);
        let (tab, words) = close_active(&changes.git.shell).expect("the comparison has words");

        // Act
        let is_there = bring_back(&changes.git.shell, &words);

        // Assert
        assert!(is_there && before.is_some(), "{id} {arguments:?}");
        assert_eq!((shown(&changes), active_tab(&changes.git.shell)), (before, Some(tab)), "{id} {arguments:?}");
    }
}

/// Covers COMPARE-016: no text of a file and no name of a person is in the words.
#[test]
fn words_when_a_file_is_compared_should_hold_names_only() {
    // Arrange
    let mut changes = window().expect("the window opens");
    compare(&mut changes, "git.compare-with-previous", &[("commit", COMMIT)]);

    // Act
    let (_, words) = close_active(&changes.git.shell).expect("the comparison has words");

    // Assert
    let expected = TabWords::new("git.compared-file")
        .with_path("repository", work_folder())
        .with_path("file", work_path("src/Cart.cs"))
        .with_name("versions", "previous")
        .with_name("commit", COMMIT);
    assert_eq!(words.at_place(None), expected);
}

/// Covers COMPARE-016 and COMPARE-064: a file that was deleted is compared as one again.
#[test]
fn words_when_the_file_was_deleted_should_open_the_same_comparison_again() {
    // Arrange
    let files = vec![changed("src/Cart.cs", ChangeSection::Changes, ChangeKind::Deleted)];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    changes.git.shell.reader.answer_committed_file(&last_commit(&changes), "src/Cart.cs", Some("committed\n"));
    compare(&mut changes, "git.compare-with-unmodified", &[]);
    let before = shown(&changes);
    let (tab, words) = close_active(&changes.git.shell).expect("the comparison has words");

    // Act
    bring_back(&changes.git.shell, &words);

    // Assert
    assert!(tab.1.contains(":deleted:"), "{tab:?}");
    assert_eq!((shown(&changes), active_tab(&changes.git.shell)), (before, Some(tab)));
}

/// Covers COMPARE-016: the versions of a file in conflict do not come back.
#[test]
fn words_when_a_conflict_is_compared_should_be_none() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![in_conflict("src/Cart.cs")]).expect("the window opens");
    for stage in [IndexStage::Common, IndexStage::Ours, IndexStage::Theirs] {
        changes.git.shell.reader.answer_committed_file(stage.name(), "src/Cart.cs", Some("text\n"));
    }
    compare(&mut changes, "git.compare-conflict", &[("sides", "current")]);

    // Act
    let words = changes.git.shell.context.read(|app| active_document(app).map(|entry| entry.words(app)));

    // Assert
    assert_eq!(words, Some(None));
}

/// Covers COMPARE-016 and COMPARE-063: what cannot be compared any more is said in the tab, which can be tried again.
#[test]
fn show_returning_tab_when_something_is_gone_should_say_so_in_the_tab() {
    let other = "d".repeat(40);
    let file = |kept: &str| TabWords::new("git.compared-file").with_path("file", work_path("src/Cart.cs")).with_name("versions", kept);
    let cases = [
        ("another repository", file("lastCommit").with_path("repository", work_path("other")), "another repository"),
        ("a commit", file("previous").with_name("commit", other.as_str()).with_path("repository", work_folder()), "no commit"),
        ("details", TabWords::new("git.commit-details").with_name("commit", other.as_str()).with_path("repository", work_folder()), "no commit"),
        ("a file", file("lastCommit").with_path("file", work_path("Gone.cs")).with_path("repository", work_folder()), "no text"),
    ];
    for (case, words, expected) in cases {
        // Arrange
        let changes = window().expect("the window opens");

        // Act
        let is_there = bring_back(&changes.git.shell, &words);

        // Assert
        let said = problem(&changes.git.shell);
        assert!(is_there && said.contains(expected), "case: {case}, said: {said}");
        let words_after = changes.git.shell.context.read(|app| active_document(app).and_then(|entry| entry.words(app)));
        assert_eq!(words_after, Some(words), "case: {case}");
    }
}

/// Covers COMPARE-016 and COMPARE-106: words that no tab has, as in a file that somebody else has written, bring nothing back.
#[test]
fn show_returning_tab_when_the_words_make_no_sense_should_bring_back_nothing() {
    // Arrange
    let changes = window().expect("the window opens");
    let file = || TabWords::new("git.compared-file").with_path("repository", work_folder()).with_path("file", work_path("src/Cart.cs"));
    let commits = || TabWords::new("git.compared-commits").with_path("repository", work_folder());
    let details = || TabWords::new("git.commit-details").with_path("repository", work_folder());
    let cases = [
        file(),
        file().with_name("versions", "everything"),
        file().with_name("versions", "previous"),
        file().with_name("versions", "previous").with_name("commit", "--output=x"),
        file().with_name("versions", "previous").with_name("commit", "HEAD"),
        TabWords::new("git.compared-file").with_path("repository", work_folder()).with_name("versions", "staged"),
        TabWords::new("git.compared-file").with_path("file", work_path("src/Cart.cs")).with_name("versions", "staged"),
        commits().with_name("first", "main"),
        commits().with_name("first", "--output=x").with_name("second", "main").with_name("way", "direct"),
        commits().with_name("first", " ").with_name("second", "main").with_name("way", "direct"),
        commits().with_name("first", "main").with_name("second", "feature").with_name("way", "around"),
        details(),
        details().with_name("commit", "abc"),
        details().with_name("commit", "a".repeat(65)),
        details().with_name("commit", "HEAD~1"),
        TabWords::new("git.commit-details").with_name("commit", COMMIT),
        TabWords::new("git.something-else"),
    ];

    for words in cases {
        // Act
        let is_there = bring_back(&changes.git.shell, &words);

        // Assert
        assert!(!is_there, "{words:?}");
    }
}

/// Waits until the active tab of `shell` has read which files differ, and returns their state.
fn compared_files(shell: &GitShell) -> Value {
    shell.wait_until("the tab has read what it compares", |waiting| field(&state(waiting, "comparison.files"), "/isReading") == Some(json!(false)));
    state(shell, "comparison.files")
}

/// Opens `repository` and compares `main` with `feature` directly.
fn compare_branches(repository: &TestRepository) -> GitShell {
    let mut shell = shell_with_repository(repository);
    let outcome = shell.run("git.compare-branches", &[("branch", "main"), ("with", "feature"), ("way", "direct")]);
    assert_eq!(outcome, CommandOutcome::Completed);
    compared_files(&shell);
    shell
}

/// Covers COMPARE-016: two branches are compared in the same way again, each with the commit that it is at by then.
#[test]
fn words_when_two_branches_are_compared_should_compare_where_they_are_now() {
    // Arrange
    let repository = repository_with_parted_branches();
    let shell = compare_branches(&repository);
    let (tab, words) = close_active(&shell).expect("the tab has words");
    repository.git(["branch", "--force", "feature", "feature~1"]).expect("git works");
    let moved = repository.git(["rev-parse", "feature"]).expect("the branch is there").trim().to_owned();

    // Act
    let is_there = bring_back(&shell, &words);

    // Assert
    let files = compared_files(&shell);
    assert!(is_there);
    assert_eq!(active_tab(&shell), Some(tab));
    assert_eq!((&files["way"], &files["compare"]["commit"]), (&json!("direct"), &json!(moved)), "{files}");
}

/// Covers COMPARE-016: a branch that is gone is told in the tab.
#[test]
fn words_when_a_branch_is_gone_should_say_so_in_the_tab() {
    // Arrange
    let repository = repository_with_parted_branches();
    let shell = compare_branches(&repository);
    let (_, words) = close_active(&shell).expect("the tab has words");
    repository.git(["branch", "-D", "feature"]).expect("git works");

    // Act
    bring_back(&shell, &words);

    // Assert
    assert_eq!(compared_files(&shell)["problem"], json!("There is no branch \"feature\"."));
}

/// Covers COMPARE-016 and GITHISTORY-050: two commits are compared again, and the details of one are there again.
#[test]
fn words_when_commits_are_shown_should_open_the_same_tabs_again() {
    // Arrange
    let repository = repository_with_parted_branches();
    let mut shell = shell_with_repository(&repository);
    let [older, newer] = ["feature~1", "feature"].map(|name| repository.git(["rev-parse", name]).expect("the commit is there").trim().to_owned());
    shell.run("git.compare-commits", &[("commit", &older), ("other-commit", &newer)]);
    let before = compared_files(&shell);
    shell.run("git.show-compared-commit", &[("side", "compare")]);
    let (details, details_words) = close_active(&shell).expect("the details have words");
    let (tab, words) = close_active(&shell).expect("the comparison has words");

    // Act
    bring_back(&shell, &words);
    let after = compared_files(&shell);
    let compared = active_tab(&shell);
    bring_back(&shell, &details_words);
    let is_open = |waiting: &GitShell| {
        let state = waiting.context.read(|app| active_document(app).map(|entry| entry.state(app))).unwrap_or_default();
        state.get("commit") == Some(&json!(newer))
    };
    shell.wait_until("the details are there", is_open);

    // Assert
    assert_eq!((compared, active_tab(&shell)), (Some(tab), Some(details)));
    assert_eq!(after["files"], before["files"]);
}

/// Covers COMPARE-016 and COMPARE-105: an agent reads no more of a comparison that came back than of one that was opened, and nothing of why one was not.
#[test]
fn show_returning_tab_when_an_agent_reads_it_should_follow_its_folders() {
    // Arrange
    let mut changes = window().expect("the window opens");
    let closed = ClosedFolder::new(work_path("src"), "This did not run. The folder is closed.");
    changes.git.shell.context.update(|app| ClosedFolders::close(app, closed));
    compare(&mut changes, "git.compare-with-previous", &[("commit", COMMIT)]);
    let (_, words) = close_active(&changes.git.shell).expect("the comparison has words");
    let told = |shell: &GitShell| {
        let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));
        shell.context.update(|app| {
            CommandDispatcher::run_for(app, agent, |agent_app| {
                [StateRegistry::read(agent_app, "shell.documents"), StateRegistry::read(agent_app, "comparison.active")].map(Option::unwrap_or_default)
            })
        })
    };

    // Act
    bring_back(&changes.git.shell, &words);

    // Assert
    let [documents, comparison] = told(&changes.git.shell);
    assert!(!documents.to_string().contains("c1c2c3c4"), "the title names no commit to an agent: {documents}");
    assert_eq!(comparison, json!({ "withheld": true }));
    let outcome = run_as_agent(&changes.git.shell, None, &[], "comparison.go-to-difference", &[("index", "0")]);
    assert!(!matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
}

/// Covers COMPARE-016: a comparison whose file was deleted, or is there again, since its solution closed takes the place of the tab that waited for it, pinned
/// as that was.
#[test]
fn show_returning_tab_when_the_file_was_deleted_or_is_back_should_keep_the_place_and_the_pin() {
    let (deleted, changed_again) = (changed("src/Cart.cs", ChangeSection::Changes, ChangeKind::Deleted), modified("src/Cart.cs"));
    let (with_last_commit, not_staged) = (Vec::new(), vec![("section", "changes")]);
    let cases = [
        ("deleted, last commit", &with_last_commit, [&changed_again, &deleted]),
        ("deleted, not staged", &not_staged, [&changed_again, &deleted]),
        ("back, last commit", &with_last_commit, [&deleted, &changed_again]),
        ("back, not staged", &not_staged, [&deleted, &changed_again]),
    ];
    for (case, arguments, [before, after]) in cases {
        // Arrange
        let mut changes = ChangesWindow::with_files(vec![before.clone()]).expect("the window opens");
        changes.git.shell.context.update(register_text_editor).expect("the editor can be registered");
        changes.git.shell.reader.answer_committed_file(&last_commit(&changes), "src/Cart.cs", Some("committed\n"));
        compare(&mut changes, "git.compare-with-unmodified", arguments);
        let (_, words) = close_active(&changes.git.shell).expect("the comparison has words");
        changes.read_again(vec![after.clone()]).expect("the repository is read");
        changes.git.shell.reader.answer_committed_file(&last_commit(&changes), "src/Cart.cs", Some("committed\n"));
        let shell = &changes.git.shell;

        // Act
        let is_there = shell.context.update(|app| {
            let is_there = show_returning_tab(words, app);
            let waiting = active_document(app).map_or_default(|entry| entry.path().to_path_buf());
            shell.documents.update(app, |well, context| well.toggle_pinned(&waiting, context)).expect("the tab waits");
            is_there
        });
        shell.context.run_until_parked();

        // Assert
        let (_, identifier) = active_tab(shell).expect("a tab is shown");
        let (count, is_pinned) = shell.context.read(|app| {
            let well = shell.documents.read(app);
            (well.documents().len(), well.is_pinned(Path::new(&identifier)))
        });
        assert!(is_there, "case: {case}");
        assert_eq!((count, is_pinned), (1, true), "case: {case}, tab: {identifier}, said: {}", problem(shell));
        assert_eq!(identifier.contains(":deleted:"), after.kind == ChangeKind::Deleted, "case: {case}, tab: {identifier}");
    }
}
