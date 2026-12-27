//! Hostile-input tests from the sweep of Git stages 3, 4 and 5: Git content that holds the field separator of the parsers (0x1f) must not make stashes,
//! branch subjects or the commits of a force push question go missing or change meaning (specs/git/stashes.md, specs/git/branches.md,
//! specs/git/fetch-pull-push.md).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_commands::CommandOutcome;
use rustide_git::{ALLOW_FORCE_PUSH, fixtures::TestRepository};
use rustide_user_interface::{SettingsRegistry, StateRegistry};
use serde_json::Value;

use crate::{branches_support::shell_with_repository, remote_operations::add_bare_remote};

/// Returns the URL of the folder `path` on this computer.
fn url_of(path: &Path) -> String {
    if cfg!(windows) { format!("file:///{}", path.to_string_lossy().replace('\\', "/")) } else { format!("file://{}", path.to_string_lossy()) }
}

/// Clones `remote` into a folder `name` beside the repository and returns its path.
///
/// # Errors
///
/// Returns why Git could not clone the remote.
fn clone_remote(repository: &TestRepository, remote: &Path, name: &str) -> io::Result<PathBuf> {
    let path = repository.root().join(name);
    repository.git_in(repository.root(), ["clone", "--quiet", "-b", "main", &url_of(remote), name], b"")?;
    Ok(path)
}

/// Writes `text` to `name` in `folder`, creating folders, commits all changes there and pushes `main` when `push` is true.
///
/// # Errors
///
/// Returns why Git could not make the commit or push it.
fn commit_in(repository: &TestRepository, folder: &Path, name: &str, text: &str, message: &str, push: bool) -> io::Result<()> {
    let path = folder.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text)?;
    repository.git_in(folder, ["add", "--all"], b"")?;
    repository.git_in(folder, ["commit", "--quiet", "--message", message], b"")?;
    if push {
        repository.git_in(folder, ["push", "--quiet", "origin", "main"], b"")?;
    }
    Ok(())
}

/// Covers GITSTASH-002 and GITSTASH-030: a stash whose message holds the field separator 0x1f is still listed, with the whole message.
#[test]
fn stashes_when_a_stash_message_holds_the_field_separator_should_still_list_the_stash() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "base\n").expect("git works");
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    repository.git(["stash", "push", "--quiet", "--include-untracked", "--message", "before\u{1f}after"]).expect("git works");
    let shell = shell_with_repository(&repository);

    // Act
    let state = shell.context.read(|app| StateRegistry::read(app, "git.stashes")).unwrap_or_default();
    let stashes = state.get("stashes").and_then(Value::as_array).cloned().unwrap_or_default();

    // Assert
    assert_eq!(stashes.len(), 1, "the stash stays in the list: {state}");
    let message = stashes.first().and_then(|stash| stash.get("message")).and_then(Value::as_str).unwrap_or_default();
    assert!(message.contains("before") && message.contains("after"), "the whole message is kept: {message:?}");
}

/// Covers GITREMOTE-044: a server commit whose subject holds the field separator 0x1f keeps its whole summary and its author in the Force Push question.
#[test]
fn force_push_when_a_server_commit_subject_holds_the_field_separator_should_keep_summary_and_author() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "line\n").expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let base = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "first\u{1f}second", true).expect("git works");
    repository.git(["fetch", "origin"]).expect("git works");
    repository.git(["merge", "--ff-only", "--quiet", "origin/main"]).expect("git works");
    repository.git(["reset", "--hard", "--quiet", &base]).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_with_repository(&repository);
    shell.context.update(|app| SettingsRegistry::set(app, &ALLOW_FORCE_PUSH, true));

    // Act
    let asked = shell.run("git.force-push", &[]);
    let question = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let detail = question
        .get("items")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|item| item.get("detail"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert!(detail.contains("Ada Example <ada@example.invalid>"), "the author is whole: {detail:?}");
    assert!(detail.contains("first") && detail.contains("second"), "the summary is whole: {detail:?}");
}

/// Covers GITBASE-090 and GITREMOTE-044: marks that turn the direction of writing and control characters in a server commit are replaced in the question before
/// a force push.
#[test]
fn force_push_when_a_server_commit_changes_how_text_is_written_should_replace_its_marks_in_the_question() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "line\n").expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let base = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "first\u{202E}tsal\u{1b}[31m", true).expect("git works");
    repository.git(["fetch", "origin"]).expect("git works");
    repository.git(["merge", "--ff-only", "--quiet", "origin/main"]).expect("git works");
    repository.git(["reset", "--hard", "--quiet", &base]).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_with_repository(&repository);
    shell.context.update(|app| SettingsRegistry::set(app, &ALLOW_FORCE_PUSH, true));

    // Act
    let asked = shell.run("git.force-push", &[]);
    let question = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    let detail = question.pointer("/items/0/detail").and_then(Value::as_str).unwrap_or_default();
    assert!(detail.ends_with("first\u{FFFD}tsal\u{FFFD}[31m"), "{detail:?}");
}
