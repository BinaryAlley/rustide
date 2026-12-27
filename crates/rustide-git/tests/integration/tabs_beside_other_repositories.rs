//! Integration tests for annotated files, compared branches and the details of commits while another repository is shown (specs/editor/comparison.md,
//! COMPARE-072 and COMPARE-073; specs/git/connections-to-other-features.md, GITLINK-041; specs/git/git-repository-window.md, GITHISTORY-050).

use std::path::Path;

use rustide_editor_view::register_text_editor;
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::active_document;
use serde_json::{Value, json};

use crate::{
    branches_support::shell_with_repository,
    compared_commits::repository_with_parted_branches,
    compared_commits_tab::state,
    git_shell::{GitShell, field},
    repository_window::{RepositoryWindow, example_repository},
};

/// The command that shows who changed the lines of a file.
const ANNOTATE: &str = "git.toggle-annotate";

/// The command that opens the details of a commit in a tab.
const OPEN_DETAILS: &str = "git.open-commit-details-in-new-tab";

/// Returns the id of the commit that `name` stands for in the repository at `folder`, for which `repository` runs Git.
#[expect(clippy::expect_used, reason = "a test helper: without what it reads the test cannot go on")]
fn id_in(repository: &TestRepository, folder: &Path, name: &str) -> String {
    repository.git_in(folder, ["rev-parse", name], b"").expect("the commit is there").trim().to_owned()
}

/// Shows the repository at `folder` in `shell`, as opening a solution there does. The tabs stay open.
fn show_repository_at(shell: &mut GitShell, folder: &Path) {
    shell.open_solution(folder);
    shell.finish_reading();
}

/// Returns the state of the active tab.
fn active_state(shell: &GitShell) -> Value {
    shell.context.read(|app| active_document(app).map(|entry| entry.state(app))).unwrap_or_default()
}

/// Covers GITLINK-041: running it again brings the tab up to date, also when the file belongs to a repository inside the first one by then. The tab keeps the
/// repository that it was opened with and asks that one about a commit of the other, so that the lines have no notes.
#[test]
fn toggle_annotate_when_the_file_is_in_another_repository_by_then_should_ask_that_one() {
    // Arrange
    let repository = TestRepository::new().expect("a repository can be made");
    repository.commit_file("inner/a.txt", "one\ntwo\n").expect("the file can be committed");
    let mut shell = shell_with_repository(&repository);
    let path = repository.path("inner/a.txt").to_string_lossy().into_owned();
    shell.run(ANNOTATE, &[("path", &path)]);
    shell.wait_until("the tab is there", |waiting| field(&state(waiting, "git.annotations"), "/isReading") == Some(json!(false)));
    let inner = repository.path("inner");
    for arguments in [&["init", "--quiet"][..], &["add", "a.txt"], &["commit", "--quiet", "--message", "begin inside"]] {
        repository.git_in(&inner, arguments.iter().copied(), b"").expect("git works inside");
    }
    let commit = id_in(&repository, &inner, "HEAD");
    show_repository_at(&mut shell, &inner);

    // Act
    shell.run(ANNOTATE, &[("path", &path)]);
    shell.wait_until("the notes are read again", |waiting| {
        let told = state(waiting, "git.annotations");
        told["isReading"] == json!(false) && told["commit"] == json!(commit)
    });

    // Assert
    let told = state(&shell, "git.annotations");
    assert_eq!((&told["problem"], &told["lines"][0]["commit"]), (&Value::Null, &json!(commit)), "{told}");
}

/// Covers COMPARE-073: branches of the repository that is shown are compared, also when branches with the same names of another one are in a tab. Both tabs
/// have the same identifier, so the tab of the other repository comes to the front in place of the comparison that was asked for.
#[test]
fn compare_branches_when_a_tab_has_the_same_names_of_another_repository_should_compare_those_that_are_shown() {
    // Arrange
    let (first, second) = (repository_with_parted_branches(), TestRepository::new().expect("a repository can be made"));
    second.commit_file("start.txt", "start\n").expect("the file can be committed");
    second.git(["checkout", "--quiet", "-b", "feature"]).expect("git works");
    second.commit_file("only-here.txt", "here\n").expect("the file can be committed");
    let mut shell = shell_with_repository(&first);
    let names = [("branch", "main"), ("with", "feature")];
    let is_read = |waiting: &GitShell| field(&state(waiting, "comparison.files"), "/isReading") == Some(json!(false));
    shell.run("git.compare-branches", &names);
    shell.wait_until("the first two are read", is_read);
    show_repository_at(&mut shell, &second.folder());

    // Act
    shell.run("git.compare-branches", &names);
    shell.wait_until("the other two are read", is_read);

    // Assert
    let told = state(&shell, "comparison.files");
    assert_eq!((&told["fileCount"], &told["files"][0]["path"]), (&json!(1), &json!("only-here.txt")), "{told}");
}

/// Covers COMPARE-072 and GITHISTORY-050: the details of a commit belong to the repository that they were opened from. When another one has the same commit, as
/// a copy has, the tab of that one comes to the front, and its menu is about files that are not those of the repository that is shown.
#[test]
fn open_commit_details_in_new_tab_when_a_copy_has_the_commit_open_should_show_those_of_the_repository_that_is_shown() {
    // Arrange
    let (first, copy) = (example_repository(), TestRepository::new().expect("a repository can be made"));
    let first_folder = first.folder();
    copy.git(["fetch", "--quiet", &first_folder.to_string_lossy(), "main"]).expect("the commits can be copied");
    copy.git(["reset", "--quiet", "--hard", "FETCH_HEAD"]).expect("git works");
    let commit = id_in(&first, &first_folder, "HEAD");
    let mut window = RepositoryWindow::open(first).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("the editor registers once");
    drop(window.run(OPEN_DETAILS, &[("commit", &commit)]));
    window.wait_state("comparison.active", |told| told["differenceCount"].is_number());
    window.right_click("git-commit-files-row-1");
    let of_the_first = active_state(&window.git.shell)["contextMenu"].clone();
    window.press("escape");
    show_repository_at(&mut window.git.shell, &copy.folder());

    // Act
    drop(window.run(OPEN_DETAILS, &[("commit", &commit)]));
    window.wait_state("comparison.active", |told| told["differenceCount"].is_number());
    window.right_click("git-commit-files-row-1");

    // Assert
    let menu = active_state(&window.git.shell)["contextMenu"].clone();
    assert_eq!((&of_the_first[0]["label"], &of_the_first[0]["isEnabled"]), (&json!("Open"), &json!(true)), "{of_the_first}");
    assert_eq!(menu, of_the_first);
}

/// Covers COMPARE-073 and GITHISTORY-050: the link to one of the two compared commits shows its details also when another repository is shown by then. They are
/// looked for in the repository that is shown, which does not have the commit, so they say that the files cannot be read.
#[test]
fn show_compared_commit_when_another_repository_is_shown_should_show_the_commit_of_the_comparison() {
    // Arrange
    let (first, second) = (example_repository(), TestRepository::new().expect("a repository can be made"));
    second.commit_file("other.txt", "other\n").expect("the file can be committed");
    let folder = first.folder();
    let [older, newer] = ["HEAD~1", "HEAD"].map(|name| id_in(&first, &folder, name));
    let mut window = RepositoryWindow::open(first).expect("the window opens");
    window.git.shell.context.update(register_text_editor).expect("the editor registers once");
    drop(window.run("git.compare-commits", &[("commit", &older), ("other-commit", &newer)]));
    window.wait_state("comparison.files", |told| told["isReading"] == json!(false));
    show_repository_at(&mut window.git.shell, &second.folder());

    // Act
    drop(window.run("git.show-compared-commit", &[("side", "compare")]));
    window.git.shell.wait_until("the details are read", |shell| {
        let told = active_state(shell);
        told["kind"] == json!("commit-details") && (told["problem"].is_string() || told["fileCount"] != json!(0))
    });

    // Assert
    let told = active_state(&window.git.shell);
    assert_eq!((&told["commit"], &told["problem"], &told["fileCount"]), (&json!(newer), &Value::Null, &json!(1)), "{told}");
}
