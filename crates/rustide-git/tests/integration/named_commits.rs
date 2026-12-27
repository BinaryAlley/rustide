//! Integration tests for commits, stashes and branches whose names are left out, shortened, hostile or used twice (specs/editor/comparison.md, COMPARE-072 to
//! COMPARE-074 and COMPARE-106; specs/git/git-repository-window.md, GITHISTORY-050; specs/git/shared-behavior.md, GITBASE-090).

use rustide_editor_view::register_text_editor;
use rustide_git::{RepositoryReader as _, fixtures::TestRepository};
use rustide_user_interface::active_document;
use serde_json::{Value, json};

use crate::{
    branches_support::shell_with_repository,
    compared_commits::repository_with_parted_branches,
    compared_commits_tab::state,
    git_shell::field,
    repository_window::{RepositoryWindow, example_repository},
};

/// The command that compares a file of a commit with the version before.
const COMPARE: &str = "git.compare-with-previous";

/// The command that opens the details of a commit in a tab.
const OPEN_DETAILS: &str = "git.open-commit-details-in-new-tab";

/// Returns the id of the commit that `name` stands for.
#[expect(clippy::expect_used, reason = "a test helper: without what it reads the test cannot go on")]
fn id_of(repository: &TestRepository, name: &str) -> String {
    repository.git(["rev-parse", name]).expect("the commit is there").trim().to_owned()
}

/// Opens the window over `repository` with the text editor.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn open(repository: TestRepository) -> RepositoryWindow {
    let window = RepositoryWindow::open(repository).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("the editor registers once");
    window
}

/// Waits until a comparison in a tab of its own is the active tab and has its differences, and returns its state.
fn compared_in_a_tab(window: &mut RepositoryWindow) -> Value {
    window.git.shell.wait_until("a comparison is the active tab", |shell| {
        let active = shell.context.read(|app| active_document(app).map(|entry| entry.path().to_string_lossy().into_owned()));
        active.is_some_and(|path| path.starts_with("comparison:"))
    });
    window.wait_state("comparison.active", |told| told["differenceCount"].is_number())
}

/// Covers COMPARE-072: without `commit` it is the one whose files are shown. While the details of a commit are the active tab, the command takes the commit
/// that the Git Repository window shows behind it, so another version is compared than the one that is seen.
#[test]
fn compare_with_previous_when_no_commit_is_named_in_the_tab_of_a_commit_should_take_that_commit() {
    // Arrange
    let repository = example_repository();
    repository.commit_file("src/Order.cs", "order\nsecond\n").expect("git works");
    repository.commit_file("src/Order.cs", "order\nsecond\nthird\n").expect("git works");
    let [seen, behind] = ["HEAD~1", "HEAD"].map(|name| id_of(&repository, name));
    let path = repository.path("src/Order.cs").to_string_lossy().into_owned();
    let mut window = open(repository);
    drop(window.run("git.show-commit-details", &[("commit", &behind)]));
    window.wait_state("git.commit-files", |files| files["fileCount"] == json!(1));
    drop(window.run(OPEN_DETAILS, &[("commit", &seen)]));
    window.wait_state("comparison.active", |told| told["right"]["version"].as_str() == seen.get(..8) && told["differenceCount"].is_number());

    // Act
    drop(window.run(COMPARE, &[("path", &path)]));
    let told = compared_in_a_tab(&mut window);

    // Assert
    assert_eq!(told["right"]["version"].as_str(), seen.get(..8), "{told}");
}

/// Covers COMPARE-072 and GITSTASH-026: `commit` can be a short id, also that of a stash. A stash is only known by its whole id, so with a short one a file
/// that Git did not know before has no text at either side.
#[test]
fn compare_with_previous_when_a_stash_is_named_by_a_short_id_should_compare_its_new_file() {
    // Arrange
    let repository = example_repository();
    repository.write("untracked.txt", "untracked\n").expect("the file can be written");
    repository.git(["stash", "push", "--quiet", "--include-untracked"]).expect("git works");
    let short: String = id_of(&repository, "stash@{0}").chars().take(10).collect();
    let path = repository.path("untracked.txt").to_string_lossy().into_owned();
    let mut window = open(repository);

    // Act
    drop(window.run(COMPARE, &[("path", &path), ("commit", &short)]));
    let told = compared_in_a_tab(&mut window);

    // Assert
    assert_eq!((&told["left"]["version"], &told["addedLineCount"]), (&json!("Does not exist"), &json!(1)), "{told}");
}

/// Covers GITHISTORY-050 and COMPARE-106: a file that is called like the id of a commit hides nothing of that commit. Git is not told where the commits end and
/// the files begin, so it refuses to choose and the files of the commit cannot be read.
#[test]
fn show_commit_details_when_a_file_is_called_like_the_commit_should_read_its_files() {
    // Arrange
    let repository = example_repository();
    let commit = id_of(&repository, "HEAD");
    repository.commit_file(&commit, "a file with the name of a commit\n").expect("git works");
    let mut window = open(repository);

    // Act
    drop(window.run("git.show-commit-details", &[("commit", &commit)]));
    let files = window.wait_state("git.commit-files", |told| told["problem"].is_string() || told["fileCount"] == json!(1));

    // Assert
    assert_eq!((&files["problem"], &files["fileCount"]), (&Value::Null, &json!(1)), "{files}");
}

/// Covers COMPARE-072 and COMPARE-106: a commit is named by at least four digits of its id. When a branch is called like these digits, Git answers with the
/// branch, and the commit counts as one that is not there.
#[test]
fn find_commit_when_a_branch_is_called_like_the_short_id_should_find_the_commit() {
    // Arrange
    let repository = example_repository();
    let commit = id_of(&repository, "HEAD~1");
    let short: String = commit.chars().take(8).collect();
    repository.git(["branch", &short, "HEAD"]).expect("git works");

    // Act
    let found = repository.program().find_commit(&repository.folder(), &short);

    // Assert
    assert_eq!(found.map(|known| known.id), Ok(commit));
}

/// Covers COMPARE-074 and COMPARE-106: a branch is compared, and not a tag of the same name.
#[test]
fn compare_branches_when_a_tag_has_the_name_of_a_branch_should_compare_the_branch() {
    // Arrange
    let repository = repository_with_parted_branches();
    repository.git(["tag", "feature", "main"]).expect("git works");
    let expected = id_of(&repository, "refs/heads/feature");
    let mut shell = shell_with_repository(&repository);

    // Act
    shell.run("git.compare-branches", &[("branch", "main"), ("with", "feature")]);
    shell.wait_until("both are read", |waiting| field(&state(waiting, "comparison.files"), "/isReading") == Some(json!(false)));

    // Assert
    let told = state(&shell, "comparison.files");
    assert_eq!((&told["problem"], &told["compare"]["commit"]), (&Value::Null, &json!(expected)), "{told}");
}

/// Covers COMPARE-073 and GITBASE-090: a branch whose name turns the direction of writing cannot make the title of the tab look like that of others. The name
/// goes into the title as it is.
#[test]
fn compare_branches_when_a_name_turns_the_direction_of_writing_should_replace_the_mark_in_the_title() {
    // Arrange
    let repository = repository_with_parted_branches();
    repository.git(["branch", "a\u{202E}niam", "feature"]).expect("git works");
    let mut shell = shell_with_repository(&repository);

    // Act
    shell.run("git.compare-branches", &[("branch", "main"), ("with", "a\u{202E}niam")]);
    shell.wait_until("both are read", |waiting| field(&state(waiting, "comparison.files"), "/isReading") == Some(json!(false)));

    // Assert
    let title = shell.context.read(|app| active_document(app).map(|entry| entry.title(app).to_string())).unwrap_or_default();
    assert!(title.contains("main with a") && !title.contains('\u{202E}'), "{title:?}");
}

/// Covers GITHISTORY-050 (AGENTS.md rule 61): the state of the tab with the details of a commit tells who wrote it, which a person reads in the tab. It has
/// only the id and the message.
#[test]
fn open_commit_details_in_new_tab_when_run_should_tell_the_author_in_the_state() {
    // Arrange
    let repository = example_repository();
    let commit = id_of(&repository, "HEAD");
    let author = repository.git(["log", "--max-count=1", "--format=%ae"]).expect("the commit is there").trim().to_owned();
    let mut window = open(repository);

    // Act
    drop(window.run(OPEN_DETAILS, &[("commit", &commit)]));
    window.wait_state("comparison.active", |told| told["differenceCount"].is_number());

    // Assert
    let told = window.git.shell.context.read(|app| active_document(app).map(|entry| entry.state(app))).unwrap_or_default();
    assert_eq!(told["commit"], json!(commit), "{told}");
    assert!(!author.is_empty() && told.to_string().contains(&author), "{author}: {told}");
}
