//! Helpers for the tests of branches (specs/git/branches.md).

use rustide_git::fixtures::TestRepository;
use rustide_user_interface::StateRegistry;
use serde_json::Value;

use crate::git_shell::{GitShell, field};

/// Returns a repository with `main` and `feature`, whose `a.txt` differs between them, checked out on `main`.
#[expect(clippy::expect_used, reason = "the test repository must be possible to create with the installed Git, or the test that asks for it fails")]
pub(crate) fn repository_with_two_branches() -> TestRepository {
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "main\n").expect("git works");
    repository.git(["checkout", "--quiet", "-b", "feature"]).expect("git works");
    repository.commit_file("a.txt", "feature\n").expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository
}

/// Returns a repository with `main` pushed to `origin`, and the remote branch `origin/topic` with another commit.
#[expect(clippy::expect_used, reason = "the test repository must be possible to create with the installed Git, or the test that asks for it fails")]
pub(crate) fn repository_with_remote() -> TestRepository {
    let repository = repository_with_two_branches();
    repository.git(["init", "--quiet", "--bare", "../remote.git"]).expect("git works");
    repository.git(["remote", "add", "origin", "../remote.git"]).expect("git works");
    repository.git(["push", "--quiet", "-u", "origin", "main"]).expect("git works");
    repository.git(["push", "--quiet", "origin", "feature:refs/heads/topic"]).expect("git works");
    repository
}

/// Opens `repository` in a shell whose service reads and changes it with the installed Git, and waits until its state is read.
#[expect(clippy::expect_used, reason = "the shell with the installed Git must be possible to create, or the test that asks for it fails")]
pub(crate) fn shell_with_repository(repository: &TestRepository) -> GitShell {
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    shell
}

/// Returns the state `git.branches`.
pub(crate) fn branches(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "git.branches")).unwrap_or_default()
}

/// Returns the state `git.branch-dialog`.
pub(crate) fn branch_dialog(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "git.branch-dialog")).unwrap_or_default()
}

/// Returns the message bar entry of `git.repository`, or null when there is none.
pub(crate) fn message(shell: &GitShell) -> Value {
    field(&shell.repository(), "/message").unwrap_or(Value::Null)
}

/// Returns the text of the message bar, or an empty text when it is closed.
pub(crate) fn message_text(shell: &GitShell) -> String {
    field(&shell.repository(), "/message/text").and_then(|text| text.as_str().map(str::to_owned)).unwrap_or_default()
}

/// Waits, for as long as the installed Git takes, until the read of the branches that runs has ended and what it found is in state.
pub(crate) fn finish_branch_reading(shell: &mut GitShell) {
    shell.context.executor().allow_parking();
    loop {
        let (sender, changed) = async_channel::bounded(1);
        let _subscription = shell.service.as_ref().map(|service| {
            shell.context.update(|app| {
                app.observe(service, move |_, _| {
                    let _is_first = sender.try_send(()).is_ok();
                })
            })
        });
        shell.context.run_until_parked();
        if branches(shell).get("isReading") != Some(&Value::Bool(true)) {
            break;
        }
        let _is_notified = shell.context.foreground_executor().block_test(changed.recv()).is_ok();
    }
}

/// Opens the branch picker with `git.show-branch-picker` and waits until the branches are read.
pub(crate) fn load_branches(shell: &mut GitShell) -> Value {
    shell.run("git.show-branch-picker", &[]);
    finish_branch_reading(shell);
    branches(shell)
}

/// Waits until the repository and the branches are read and no operation runs.
pub(crate) fn finish_all(shell: &mut GitShell) {
    shell.finish_reading();
    finish_branch_reading(shell);
    shell.context.run_until_parked();
}

/// Returns the names of the branches in `state` from row `from` on, each with its remote flag.
pub(crate) fn branch_names(state: &Value) -> Vec<(String, bool)> {
    state.get("branches").and_then(Value::as_array).map_or_else(Vec::new, |branches| {
        branches.iter().filter_map(|branch| Some((branch.get("name")?.as_str()?.to_owned(), branch.get("isRemote")?.as_bool()?))).collect()
    })
}

/// Returns the branch named `name` in `state`.
pub(crate) fn branch<'a>(state: &'a Value, name: &str) -> Option<&'a Value> {
    state.get("branches")?.as_array()?.iter().find(|branch| branch.get("name") == Some(&Value::String(name.to_owned())))
}
