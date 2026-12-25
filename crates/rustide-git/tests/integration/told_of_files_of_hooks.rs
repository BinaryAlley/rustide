//! Behavior tests for what the language host hears of files that a hook writes during a Git operation (DIAG-016 in specs/editor/diagnostics.md).

use std::fs;

use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{LanguageHost, fixtures::expect_other_threads};
use rustide_workspace::{
    LanguageHostClient,
    fixtures::{FakeHostProcess, FakeLanguageHost},
};

use crate::{
    branches_support::{load_branches, shell_with_repository},
    git_shell::GitShell,
    untrusted_repository::make_executable,
};

/// Opens `repository` in a shell with a language host that the test plays.
#[expect(clippy::expect_used, reason = "the stand-in for the host must start, or the test that asks for it fails")]
fn told_shell(repository: &TestRepository) -> (GitShell, LanguageHostClient, FakeHostProcess) {
    let mut shell = shell_with_repository(repository);
    load_branches(&mut shell);
    shell.run("git.close-branch-picker", &[]);
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    expect_other_threads(&shell.context);
    let host = fake_host.start_with_workspace(&client).expect("the host starts");
    shell.context.update(|app| LanguageHost::set(app, client.clone()));
    (shell, client, host)
}

/// Covers DIAG-016: a hook that writes files during a commit changes them, although committing alone changes none.
#[test]
fn commit_all_when_a_hook_writes_a_file_should_tell_the_language_host_of_it() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write("other.cs", "class Other;\n").expect("the folder is writable");
    repository.commit_file("a.cs", "class A;\n").expect("git works");
    repository.write("a.cs", "class Changed;\n").expect("the folder is writable");
    let hook = repository.path(".git/hooks/pre-commit");
    fs::create_dir_all(repository.path(".git/hooks")).expect("the folder can be made");
    fs::write(&hook, "#!/bin/sh\nprintf 'class Formatted;\\n' > other.cs\n").expect("the hook can be written");
    make_executable(&hook);
    let (mut shell, client, mut host) = told_shell(&repository);
    shell.run("git.set-commit-message", &[("text", "the message")]);

    // Act
    shell.run("git.commit-all", &[]);
    shell.finish_reading();
    let told = host.told_changes(&client).expect("the client's messages arrive").concat();

    // Assert
    assert_eq!(fs::read_to_string(repository.path("other.cs")).ok().as_deref(), Some("class Formatted;\n"), "the hook did not run");
    assert_eq!(told, [repository.path("other.cs").to_string_lossy()]);
}
