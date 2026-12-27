//! Integration tests for what a tab of a repository does while another one is shown, and for what an agent reads of Git's reasons
//! (specs/git/shared-behavior.md, GITBASE-104; specs/git/connections-to-other-features.md, GITLINK-041 and GITLINK-043; specs/editor/comparison.md,
//! COMPARE-051, COMPARE-073 and COMPARE-080).

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{CommandDispatcher, StateRegistry, active_document};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, run_as_agent},
    branches_support::shell_with_repository,
    compared_commits_tab::state,
    git_shell::{GitShell, field},
    repository_window::RepositoryWindow,
};

/// The command that shows who changed the lines of a file.
const ANNOTATE: &str = "git.toggle-annotate";

/// The state with the notes.
const ANNOTATIONS: &str = "git.annotations";

/// The state of the active comparison.
const COMPARISON: &str = "comparison.active";

/// Returns a repository in which the second line of `a.txt` was changed by the last commit.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn repository_with_a_changed_line() -> TestRepository {
    let repository = TestRepository::new().expect("a repository can be made");
    repository.commit_file("a.txt", "one\ntwo\n").expect("the file can be committed");
    repository.commit_file("a.txt", "one\n2\n").expect("the file can be committed");
    repository
}

/// Returns another repository, which has none of the commits of the first.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn other_repository() -> TestRepository {
    let repository = TestRepository::new().expect("a repository can be made");
    repository.commit_file("other.txt", "other\n").expect("the file can be committed");
    repository
}

/// Returns the id of the last commit of `repository`.
fn last_commit(repository: &TestRepository) -> String {
    repository.git(["rev-parse", "HEAD"]).unwrap_or_default().trim().to_owned()
}

/// Returns a shell over `repository` with the text editor, in which `command` was run for `a.txt`.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn shell_after(repository: &TestRepository, command: &'static str) -> GitShell {
    let mut shell = shell_with_repository(repository);
    shell.context.update(register_text_editor).expect("nothing else has registered it");
    shell.run(command, &[("path", &repository.path("a.txt").to_string_lossy())]);
    shell
}

/// Waits until the notes of the active tab are read, and returns their state.
fn annotated(shell: &GitShell) -> Value {
    shell.wait_until("the notes are read", |waiting| field(&state(waiting, ANNOTATIONS), "/isReading") == Some(json!(false)));
    state(shell, ANNOTATIONS)
}

/// Shows the repository `other` in `shell`, as opening a solution there does, and lets everything that follows it end. The tabs stay open.
fn show(shell: &mut GitShell, other: &TestRepository) {
    shell.open_solution(&other.folder());
    shell.finish_reading();
    shell.context.run_until_parked();
}

/// Returns the state `name` as an agent reads it.
fn read_as_agent(shell: &GitShell, name: &'static str) -> Value {
    let agent = CommandOrigin::Agent(None);
    shell.context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| StateRegistry::prepare(agent_app, name))).detach();
    shell.context.run_until_parked();
    shell.context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| StateRegistry::read(agent_app, name))).unwrap_or_default()
}

/// Covers GITBASE-104 and GITLINK-041: the notes of a file stay as they are when another repository is shown, which does not have the file.
#[test]
fn annotations_when_another_repository_is_shown_should_stay_as_they_are() {
    // Arrange
    let (repository, other) = (repository_with_a_changed_line(), other_repository());
    let mut shell = shell_after(&repository, ANNOTATE);
    let before = annotated(&shell);

    // Act
    show(&mut shell, &other);

    // Assert
    let after = annotated(&shell);
    assert_eq!(before["lines"][1]["commit"], json!(last_commit(&repository)), "{before}");
    assert_eq!((&after["problem"], &after["commit"], &after["lines"]), (&Value::Null, &before["commit"], &before["lines"]), "{after}");
}

/// Covers GITBASE-104 and GITLINK-043: the menu of a note offers no history while another repository is shown, whose history the window has. What is about the
/// commit works on, and shows it from the repository of the tab.
#[test]
fn caret_note_when_another_repository_is_shown_should_only_offer_what_the_repository_of_the_tab_can_do() {
    // Arrange
    let (repository, other) = (repository_with_a_changed_line(), other_repository());
    let commit = last_commit(&repository);
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("nothing else has registered it");
    drop(window.run(ANNOTATE, &[("path", &window.repo.path("a.txt").to_string_lossy())]));
    annotated(&window.git.shell);
    drop(window.run("edit.go-to-line", &[("line", "2")]));
    show(&mut window.git.shell, &other);

    // Act
    let rows = annotated(&window.git.shell)["caretNote"]["contextMenu"].as_array().cloned().unwrap_or_default();
    drop(window.run("git.open-commit-details-in-new-tab", &[("commit", &commit)]));
    let shell = &window.git.shell;
    let details = |waiting: &GitShell| waiting.context.read(|app| active_document(app).map(|entry| entry.state(app))).unwrap_or_default();
    shell.wait_until("the details are read", |waiting| details(waiting)["kind"] == json!("commit-details") && details(waiting)["fileCount"] == json!(1));

    // Assert
    let offered: Vec<(&Value, &Value)> = rows.iter().filter(|row| row["label"].is_string()).map(|row| (&row["label"], &row["isEnabled"])).collect();
    let expected = [("View Commit Details", true), ("View History", false), ("Compare with Previous...", true), ("Annotate This Version", true)];
    assert_eq!(json!(offered), json!(expected));
    assert_eq!((&details(shell)["commit"], &details(shell)["problem"]), (&json!(commit), &Value::Null));
}

/// Covers GITBASE-104 and GITHISTORY-050: the Git Repository window shows the details of the repository that is shown, also when the one before has the same
/// commit.
#[test]
fn show_commit_details_when_a_copy_with_the_commit_is_shown_should_compare_its_file() {
    // Arrange
    let (repository, copy) = (repository_with_a_changed_line(), TestRepository::new().expect("a repository can be made"));
    copy.git(["fetch", "--quiet", &repository.folder().to_string_lossy(), "main"]).expect("the commits can be copied");
    copy.git(["reset", "--quiet", "--hard", "FETCH_HEAD"]).expect("git works");
    let (commit, file) = (last_commit(&repository), json!(copy.path("a.txt").to_string_lossy()).to_string());
    let mut window = RepositoryWindow::open(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("nothing else has registered it");
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    let before = window.wait_state(COMPARISON, |told| told["differenceCount"].is_number());
    show(&mut window.git.shell, &copy);

    // Act
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    let after = window.wait_state(COMPARISON, |told| told["differenceCount"].is_number() && told["right"]["path"] != before["right"]["path"]);

    // Assert
    assert!(!before.to_string().contains(&file) && after.to_string().contains(&file), "{before}, {after}");
}

/// Covers GITBASE-104, GITLINK-043 and COMPARE-089: the version of a note's commit is compared and annotated in the repository of the tab, whichever is shown.
#[test]
fn commands_of_a_note_when_another_repository_is_shown_should_ask_the_repository_of_the_tab() {
    for (command, name) in [("git.compare-with-previous", COMPARISON), ("git.annotate-version", ANNOTATIONS)] {
        // Arrange
        let (repository, other) = (repository_with_a_changed_line(), other_repository());
        let mut shell = shell_after(&repository, ANNOTATE);
        annotated(&shell);
        show(&mut shell, &other);
        let tabs = shell.open_paths().len();

        // Act
        let outcome = shell.run(command, &[("path", &repository.path("a.txt").to_string_lossy()), ("commit", &last_commit(&repository))]);
        shell.wait_until("the version is shown", |waiting| waiting.open_paths().len() > tabs && !state(waiting, name).is_null());

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
    }
}

/// Covers GITBASE-104, COMPARE-051 and COMPARE-080: a comparison with the last commit stays as it is when another repository is shown, and nothing can be
/// staged in it, because staging changes the repository that is shown.
#[test]
fn stage_difference_when_another_repository_is_shown_should_be_disabled() {
    // Arrange
    let (repository, other) = (repository_with_a_changed_line(), other_repository());
    repository.write("a.txt", "one\ntwo again\n").expect("the file can be written");
    let mut shell = shell_after(&repository, "git.compare-with-unmodified");
    shell.wait_until("the difference is known", |waiting| state(waiting, COMPARISON)["differenceCount"] == json!(1));
    let (before, is_offered) = (state(&shell, COMPARISON), shell.is_enabled("git.stage-difference"));

    // Act
    show(&mut shell, &other);

    // Assert
    let after = state(&shell, COMPARISON);
    assert_eq!((&after["left"], &after["differenceCount"]), (&before["left"], &before["differenceCount"]), "{after}");
    assert_eq!((is_offered, shell.is_enabled("git.stage-difference")), (true, false));
}

/// Covers GITBASE-104 and GITLINK-041: annotating the version of a commit that two repositories have opens one tab for each of them.
#[test]
fn annotate_version_when_a_copy_has_the_commit_should_open_a_tab_of_its_own() {
    // Arrange
    let (repository, copy) = (repository_with_a_changed_line(), TestRepository::new().expect("a repository can be made"));
    copy.git(["fetch", "--quiet", &repository.folder().to_string_lossy(), "main"]).expect("the commits can be copied");
    copy.git(["reset", "--quiet", "--hard", "FETCH_HEAD"]).expect("git works");
    let (commit, [first, second]) = (last_commit(&repository), [&repository, &copy].map(|known| known.path("a.txt").to_string_lossy().into_owned()));
    let mut shell = shell_with_repository(&repository);
    shell.run("git.annotate-version", &[("path", &first), ("commit", &commit)]);
    annotated(&shell);
    show(&mut shell, &copy);

    // Act
    shell.run("git.annotate-version", &[("path", &second), ("commit", &commit)]);
    shell.wait_until("the other version is shown", |waiting| waiting.open_paths().len() == 2);

    // Assert
    assert_eq!(annotated(&shell)["path"], json!(second));
}

/// Covers GITBASE-104 and MCPOPTIONS-062: without a path the comparison with the last commit takes the active document. When that is closed to the agent, it is
/// refused before anything is said about the file.
#[test]
fn compare_with_unmodified_when_the_active_document_is_closed_to_the_agent_should_only_refuse() {
    // Arrange
    let repository = TestRepository::new().expect("a repository can be made");
    repository.commit_file("Shop/open.txt", "open\n").expect("the file can be committed");
    repository.write("Other/new.txt", "new\n").expect("the file can be written");
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.path("Shop"));
    shell.finish_reading();
    shell.open_document(&repository.path("Other/new.txt"));

    // Act
    let outcome = run_as_agent(&shell, None, &[], "git.compare-with-unmodified", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() });
}

/// Covers GITBASE-104 and COMPARE-073: why two branches cannot be compared can hold what Git says, so an agent only reads that it failed. A person reads why.
#[test]
fn compared_files_when_git_cannot_compare_should_tell_an_agent_only_that() {
    // Arrange
    let repository = repository_with_a_changed_line();
    let mut shell = shell_with_repository(&repository);

    // Act
    shell.run("git.compare-branches", &[("branch", "main"), ("with", "gone-branch")]);
    shell.wait_until("the comparison has failed", |waiting| state(waiting, "comparison.files")["problem"].is_string());

    // Assert
    let [person, agent] = [state(&shell, "comparison.files"), read_as_agent(&shell, "comparison.files")].map(|told| told["problem"].clone());
    assert!(agent.is_string() && agent != person, "person: {person}, agent: {agent}");
    assert!(person.to_string().contains("gone-branch") && !agent.to_string().contains("gone-branch"), "person: {person}, agent: {agent}");
}
