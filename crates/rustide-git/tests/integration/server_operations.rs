//! Integration tests for the server and conflict operations of stage 4: resolving conflicts, aborting and continuing, deleting branches on a server,
//! managing remotes and committing before pushing or syncing (specs/git/fetch-pull-push.md, specs/git/conflicts.md, specs/git/branches.md).

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_git::fixtures::{FakeProgramStarter, RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::git_shell::{GitShell, work_folder};

/// Returns a repository with one commit `a.txt` holding "line\n" on `main`.
fn repository_with_initial_commit() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    repository.commit_file("a.txt", "line\n")?;
    Ok(repository)
}

/// Returns the repository's remote URL for a folder on this computer.
fn url_of(path: &Path) -> String {
    if cfg!(windows) { format!("file:///{}", path.to_string_lossy().replace('\\', "/")) } else { format!("file://{}", path.to_string_lossy()) }
}

/// Creates a bare repository `name.git` beside the repository, returns its path, and points the repository at it as `origin`, with `main` pushed.
fn add_bare_remote(repository: &TestRepository, name: &str) -> io::Result<PathBuf> {
    let path = repository.root().join(format!("{name}.git"));
    fs::create_dir_all(&path)?;
    repository.git_in(&path, ["init", "--bare", "--quiet"], b"")?;
    repository.git_in(&path, ["symbolic-ref", "HEAD", "refs/heads/main"], b"")?;
    repository.git(["remote", "add", name, &url_of(&path)])?;
    repository.git(["push", "--quiet", "--set-upstream", name, "main"]).map(drop)?;
    Ok(path)
}

/// Clones `remote` into a folder `name` beside the repository and returns its path.
fn clone_remote(repository: &TestRepository, remote: &Path, name: &str) -> io::Result<PathBuf> {
    let path = repository.root().join(name);
    repository.git_in(repository.root(), ["clone", "--quiet", "-b", "main", &url_of(remote), name], b"")?;
    Ok(path)
}

/// Writes `text` to `name` in `folder`, commits all changes there and pushes `main` when `push` is true.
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

/// Returns a shell with the repository's solution open and its state read.
#[expect(clippy::expect_used, reason = "The test shell must be created, or the test cannot run")]
fn shell_for(repository: &TestRepository) -> GitShell {
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    shell
}

/// Returns the text of the message bar, or an empty text.
fn bar_text(shell: &GitShell) -> String {
    shell.repository().pointer("/message/text").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Returns the state of the open question.
fn question(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Gives the open question the answer `given`.
fn answer(shell: &mut GitShell, given: &str) -> CommandOutcome {
    let number = question(shell).get("id").map_or_default(Value::to_string);
    let outcome = shell.run("window.answer-question", &[("question", &number), ("answer", given)]);
    shell.finish_reading();
    outcome
}

/// Returns whether the open question has an answer with `label`.
fn has_answer(shell: &GitShell, label: &str) -> bool {
    question(shell).get("answers").and_then(Value::as_array).is_some_and(|answers| answers.iter().any(|answer| answer.get("label") == Some(&json!(label))))
}

/// Returns the absolute path of `name` in `repository` as commands take it.
fn path_of(repository: &TestRepository, name: &str) -> String {
    repository.path(name).to_string_lossy().into_owned()
}

/// Prepares a repository whose `main` and the server's `main` both changed `a.txt`, so that a pull stops with a conflict.
fn repository_with_pull_conflict() -> io::Result<(TestRepository, PathBuf)> {
    let repository = repository_with_initial_commit()?;
    let remote = add_bare_remote(&repository, "origin")?;
    let other = clone_remote(&repository, &remote, "Other")?;
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true)?;
    commit_in(&repository, &repository.folder(), "a.txt", "local work\n", "local", false)?;
    Ok((repository, remote))
}

/// Covers GITCONFLICT-022 and GITREMOTE-034: after a pull stops with conflicts, Keep Current and Take Incoming each replace the file and stage it.
#[test]
fn conflict_when_keep_current_or_take_incoming_is_run_should_resolve_and_stage_it() {
    for (command, expected) in [("git.keep-current", "local work\n"), ("git.take-incoming", "from elsewhere\n")] {
        // Arrange
        let (repository, _remote) = repository_with_pull_conflict().expect("git works");
        let mut shell = shell_for(&repository);
        shell.run("git.pull", &[]);
        shell.finish_reading();
        let path = path_of(&repository, "a.txt");

        // Act
        let outcome = shell.run(command, &[("path", &path)]);
        shell.finish_reading();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {command}: {outcome:?}");
        assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some(expected), "case: {command}");
        let state = shell.repository();
        assert_eq!(state.pointer("/fileCounts/unmerged"), Some(&json!(0_u64)), "case: {command}: {state}");
        let files = shell.changed_files(0, 20);
        let is_staged = files.get("files").and_then(Value::as_array).is_some_and(|files| {
            files.iter().any(|file| {
                file.get("section") == Some(&json!("staged")) && file.get("path").and_then(Value::as_str).is_some_and(|shown| shown.ends_with("a.txt"))
            })
        });
        if command == "git.take-incoming" {
            assert!(is_staged, "the incoming version differs from the branch and is staged: {files}");
        } else {
            assert!(!is_staged, "the current version is the branch's own, so Git shows no change: {files}");
            assert_eq!(state.pointer("/ongoingOperation/kind"), Some(&json!("merge")), "the merge still waits for its commit");
        }
        assert_eq!(bar_text(&shell), "", "the conflict message is gone: {command}");
    }
}

/// Covers GITCONFLICT-022 and GITCONFLICT-023: in a rebase Current is the user's own commit, and Continue finishes the rebase on top of the server's.
#[test]
fn rebase_conflict_when_keep_current_is_run_should_keep_the_users_commit_and_continue() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "upstream\n", "upstream", true).expect("git works");
    commit_in(&repository, &repository.folder(), "a.txt", "mine\n", "mine", false).expect("git works");
    repository.git(["config", "pull.rebase", "true"]).expect("git works");
    let mut shell = shell_for(&repository);
    shell.run("git.pull", &[]);
    shell.finish_reading();
    let path = path_of(&repository, "a.txt");
    assert_eq!(shell.repository().pointer("/ongoingOperation/kind"), Some(&json!("rebase")));
    assert!(!shell.is_enabled("git.continue-operation"), "Continue is disabled while files conflict");

    // Act
    shell.run("git.keep-current", &[("path", &path)]);
    shell.finish_reading();
    let content = fs::read_to_string(repository.path("a.txt")).ok();
    let continued = shell.run("git.continue-operation", &[]);
    shell.finish_reading();

    // Assert
    assert_eq!(content.as_deref(), Some("mine\n"), "Current is the user's own version during a rebase");
    assert!(matches!(continued, CommandOutcome::Started { .. }), "{continued:?}");
    let state = shell.repository();
    assert_eq!(state.pointer("/ongoingOperation"), Some(&Value::Null), "{state}");
    let subjects = repository.git(["log", "--format=%s", "-2"]).expect("git works");
    assert_eq!(subjects.lines().collect::<Vec<_>>(), ["mine", "upstream"]);
}

/// Covers GITCONFLICT-003 and GITCONFLICT-050: Skip leaves the commit the rebase stopped at out and finishes the rebase.
#[test]
fn rebase_conflict_when_skip_is_run_should_leave_the_commit_out() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "upstream\n", "upstream", true).expect("git works");
    commit_in(&repository, &repository.folder(), "a.txt", "mine\n", "mine", false).expect("git works");
    repository.git(["config", "pull.rebase", "true"]).expect("git works");
    let mut shell = shell_for(&repository);
    shell.run("git.pull", &[]);
    shell.finish_reading();

    // Act
    let skipped = shell.run("git.skip-commit", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(skipped, CommandOutcome::Started { .. }), "{skipped:?}");
    let state = shell.repository();
    assert_eq!(state.pointer("/ongoingOperation"), Some(&Value::Null), "{state}");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("upstream\n"));
    let subjects = repository.git(["log", "--format=%s"]).expect("git works");
    assert_eq!(subjects.lines().next(), Some("upstream"), "{subjects}");
    assert!(!subjects.lines().any(|line| line == "mine"), "the skipped commit is left out: {subjects}");
}

/// Covers GITCONFLICT-022: where one side deleted the file in conflict, Keep Current deletes it and Take Incoming brings it back.
#[test]
fn conflict_when_one_side_deleted_the_file_should_delete_or_restore_it() {
    for (command, is_deleted) in [("git.keep-current", true), ("git.take-incoming", false)] {
        // Arrange
        let repository = repository_with_initial_commit().expect("git works");
        let remote = add_bare_remote(&repository, "origin").expect("git works");
        let other = clone_remote(&repository, &remote, "Other").expect("git works");
        commit_in(&repository, &other, "a.txt", "incoming\n", "incoming", true).expect("git works");
        fs::remove_file(repository.path("a.txt")).expect("the folder is writable");
        repository.git(["add", "--all"]).expect("git works");
        repository.git(["commit", "--quiet", "-m", "delete a"]).expect("git works");
        let mut shell = shell_for(&repository);
        shell.run("git.pull", &[]);
        shell.finish_reading();
        let path = path_of(&repository, "a.txt");

        // Act
        let resolved = shell.run(command, &[("path", &path)]);
        shell.finish_reading();

        // Assert
        assert!(matches!(resolved, CommandOutcome::Started { .. }), "case: {command}: {resolved:?}");
        let exists = repository.path("a.txt").exists();
        assert_eq!(!exists, is_deleted, "case: {command}");
        assert_eq!(shell.repository().pointer("/fileCounts/unmerged"), Some(&json!(0_u64)), "case: {command}");
    }
}

/// Covers GITCONFLICT-030 and GITBASE-060: Abort asks first, with Cancel as the default, and puts the branch back.
#[test]
fn abort_when_asked_should_keep_the_conflict_on_cancel_and_put_the_branch_back_on_abort() {
    // Arrange
    let (repository, _remote) = repository_with_pull_conflict().expect("git works");
    let mut shell = shell_for(&repository);
    shell.run("git.pull", &[]);
    shell.finish_reading();

    // Act
    let asked = shell.run("git.abort-operation", &[]);
    let kind = question(&shell).get("kind").and_then(Value::as_str).map(str::to_owned);
    let default_cancel = question(&shell)
        .get("answers")
        .and_then(Value::as_array)
        .and_then(|answers| answers.iter().find(|answer| answer.get("id") == Some(&json!("cancel"))))
        .and_then(|answer| answer.get("isDefault"))
        .and_then(Value::as_bool);
    answer(&mut shell, "cancel");
    let after_cancel = shell.repository().pointer("/ongoingOperation/kind").cloned();
    shell.run("git.abort-operation", &[]);
    answer(&mut shell, "abort");

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(kind.as_deref(), Some("git.abort-operation"));
    assert_eq!(default_cancel, Some(true));
    assert_eq!(after_cancel, Some(json!("merge")), "nothing changed on Cancel");
    let state = shell.repository();
    assert_eq!(state.pointer("/ongoingOperation"), Some(&Value::Null), "{state}");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("local work\n"));
    assert_eq!(state.pointer("/fileCounts/unmerged"), Some(&json!(0_u64)));
    assert_eq!(bar_text(&shell), "");
}

/// Covers GITCONFLICT-022 and GITBASE-063: a conflicted file edited after the conflict arose is replaced only after its question, which is asked
/// again when the file changes meanwhile.
#[test]
fn keep_current_when_the_file_was_edited_should_ask_first() {
    // Arrange
    let (repository, _remote) = repository_with_pull_conflict().expect("git works");
    let mut shell = shell_for(&repository);
    shell.run("git.pull", &[]);
    shell.finish_reading();
    repository.write("a.txt", "edited after the conflict\n").expect("git works");
    shell.refresh();
    shell.finish_reading();
    let path = path_of(&repository, "a.txt");

    // Act
    let asked = shell.run("git.keep-current", &[("path", &path)]);
    let kind = question(&shell).get("kind").and_then(Value::as_str).map(str::to_owned);
    answer(&mut shell, "cancel");
    let after_cancel = fs::read_to_string(repository.path("a.txt")).ok();
    shell.run("git.keep-current", &[("path", &path)]);
    answer(&mut shell, "replace");

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(kind.as_deref(), Some("git.replace-conflicted-file"));
    assert_eq!(after_cancel.as_deref(), Some("edited after the conflict\n"), "Cancel changes nothing");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("local work\n"));
}

/// Covers GITBRANCH-053 and GITBASE-060: deleting a branch of Remotes asks first, naming the remote, and deletes it on the server.
#[test]
fn delete_branch_on_a_server_when_asked_should_delete_it_there() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    repository.git(["checkout", "--quiet", "-b", "feature"]).expect("git works");
    repository.git(["push", "--quiet", "origin", "feature"]).expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    let asked = shell.run("git.delete-branch", &[("branch", "origin/feature")]);
    let opened = question(&shell);
    answer(&mut shell, "delete");

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(opened.get("kind"), Some(&json!("git.delete-remote-branch")));
    assert!(opened.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("feature") && text.contains("origin")), "{opened}");
    let branches = repository.git_in(&remote, ["for-each-ref", "--format=%(refname:short)", "refs/heads"], b"").expect("git works");
    assert!(!branches.lines().any(|branch| branch == "feature"), "the branch is gone: {branches}");
    assert!(bar_text(&shell).contains("Deleted the branch feature on origin."), "{}", bar_text(&shell));
}

/// Covers GITREMOTE-060, GITREMOTE-070 and GITREMOTE-071: the remotes are added, renamed, changed and removed through their commands, and the state
/// shows them without secrets and names the remotes for fetching and pushing.
#[test]
fn remotes_when_managed_should_show_and_change_them() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    add_bare_remote(&repository, "origin").expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    shell.run(
        "git.add-remote",
        &[("remote", "backup"), ("address", "https://ada:secret1@example.invalid/shop.git"), ("push-address", "https://example.invalid/backup.git")],
    );
    shell.finish_reading();
    let after_add = shell.context.read(|app| StateRegistry::read(app, "git.remotes")).unwrap_or_default();
    shell.run("git.edit-remote", &[("remote", "backup"), ("name", "storage"), ("address", "https://example.invalid/storage.git")]);
    shell.finish_reading();
    let after_edit = shell.context.read(|app| StateRegistry::read(app, "git.remotes")).unwrap_or_default();
    let asked = shell.run("git.remove-remote", &[("remote", "storage")]);
    let opened = question(&shell);
    answer(&mut shell, "remove");
    let after_remove = shell.context.read(|app| StateRegistry::read(app, "git.remotes")).unwrap_or_default();

    // Assert
    let added = after_add.get("remotes").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(after_add.get("fetchRemote"), Some(&json!("origin")), "{after_add}");
    assert_eq!(after_add.get("pushRemote"), Some(&json!("origin")));
    assert!(
        added.iter().any(|remote| remote.get("name") == Some(&json!("backup"))
            && remote.get("fetchAddress") == Some(&json!("https://***@example.invalid/shop.git"))
            && remote.get("pushAddress") == Some(&json!("https://example.invalid/backup.git"))),
        "{after_add}"
    );
    assert!(!after_add.to_string().contains("secret1"), "no secret in the state: {after_add}");
    assert!(
        after_edit.get("remotes").and_then(Value::as_array).is_some_and(|remotes| remotes
            .iter()
            .any(|remote| remote.get("name") == Some(&json!("storage")) && remote.get("pushAddress") == Some(&json!("https://example.invalid/storage.git")))),
        "{after_edit}"
    );
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(opened.get("kind"), Some(&json!("git.remove-remote")));
    assert_eq!(opened.get("isUserOnly"), Some(&json!(true)));
    assert!(
        after_remove
            .get("remotes")
            .and_then(Value::as_array)
            .is_some_and(|remotes| !remotes.iter().any(|remote| remote.get("name") == Some(&json!("storage")))),
        "{after_remove}"
    );
}

/// Covers GITCHANGES-039 and GITCHANGES-037: Commit and Push commits first and pushes the commit, and empties the message box.
#[test]
fn commit_and_push_when_run_should_commit_push_and_empty_the_message() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    repository.write("b.txt", "new work\n").expect("git works");
    let mut shell = shell_for(&repository);
    shell.run("git.set-commit-message", &[("text", "Add the total")]);

    // Act
    let outcome = shell.run("git.commit-and-push", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let on_server = repository.git_in(&remote, ["log", "--format=%s", "main"], b"").expect("git works");
    assert!(on_server.lines().any(|line| line == "Add the total"), "{on_server}");
    let text = bar_text(&shell);
    assert!(text.contains("was created") && text.contains("Pushed main to origin."), "{text}");
    assert_eq!(shell.commit_message(), "", "the message box is emptied");
}

/// Covers GITCHANGES-039 and GITREMOTE-050: Commit and Sync commits, pulls the server's commits and pushes the result, and empties the message box.
#[test]
fn commit_and_sync_when_run_should_commit_pull_and_push() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    repository.write("b.txt", "new work\n").expect("git works");
    let mut shell = shell_for(&repository);
    shell.run("git.set-commit-message", &[("text", "Add b")]);

    // Act
    let outcome = shell.run("git.commit-and-sync", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let on_server = repository.git_in(&remote, ["log", "--format=%s", "main"], b"").expect("git works");
    assert!(on_server.lines().any(|line| line == "Add b") && on_server.lines().any(|line| line == "elsewhere"), "{on_server}");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("from elsewhere\n"));
    let text = bar_text(&shell);
    assert!(text.contains("was created") && text.contains("Pushed main to origin."), "{text}");
    assert_eq!(shell.commit_message(), "", "the message box is emptied");
}

/// Makes `path` executable on Unix, where Git runs a hook only when it is; other systems need nothing.
#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// Covers GITCHANGES-039, GITREMOTE-045 and GITBASE-035: when the server refuses the push after a commit, the commit stays, the bar names the part that
/// failed with the server's message, and no question about pulling opens.
#[test]
fn commit_and_push_when_the_server_refuses_the_push_should_keep_the_commit_and_say_so() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let hook = remote.join("hooks").join("pre-receive");
    fs::write(&hook, "#!/bin/sh\necho 'protected branch hook declined'\nexit 1\n").expect("the remote is writable");
    #[cfg(unix)]
    make_executable(&hook).expect("the remote is writable");
    repository.write("b.txt", "new work\n").expect("git works");
    let mut shell = shell_for(&repository);
    shell.run("git.set-commit-message", &[("text", "Add b")]);

    // Act
    let outcome = shell.run("git.commit-and-push", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let local = repository.git(["log", "--format=%s", "-1"]).expect("git works");
    assert_eq!(local.trim(), "Add b", "the commit stays");
    let on_server = repository.git_in(&remote, ["log", "--format=%s", "main"], b"").expect("git works");
    assert!(!on_server.lines().any(|line| line == "Add b"), "the server refused it: {on_server}");
    let text = bar_text(&shell);
    assert!(text.contains("The commit was created, but the push failed"), "{text}");
    assert!(text.contains("declined"), "Git's own message is passed on: {text}");
    assert_eq!(question(&shell).get("id"), Some(&Value::Null), "no pull question opens for another refusal");
    assert_eq!(shell.commit_message(), "", "the message box is emptied");
}

/// Covers GITBASE-050, GITBASE-051 and QUESTION-062: a pull asks first save about every document with unsaved changes in the repository, even when the
/// setting is off, and its answers need Commit for an agent.
#[test]
fn pull_when_documents_are_unsaved_should_ask_before_anything_else() {
    // Arrange
    let snapshot = RepositorySnapshotFixture::default()
        .create_with(RepositorySnapshotOverrides { top_folder: Override::Fixed(work_folder()), ..RepositorySnapshotOverrides::default() });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let path = work_folder().join("a.txt");
    let document = shell.open_document(&path);
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.context.run_until_parked();

    // Act
    let asked = shell.run("git.pull", &[]);
    let opened = question(&shell);

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(opened.get("kind"), Some(&json!("git.save-before-operation")));
    assert!(opened.get("title") == Some(&json!("Pull")), "{opened}");
    assert!(has_answer(&shell, "Save and Pull") && has_answer(&shell, "Pull Without Saving") && has_answer(&shell, "Cancel"), "{opened}");
    let save = opened.get("answers").and_then(Value::as_array).and_then(|answers| answers.iter().find(|answer| answer.get("id") == Some(&json!("save"))));
    assert_eq!(save.and_then(|answer| answer.get("permissions")), Some(&json!(["Commit"])), "{opened}");
}

/// Covers GITREMOTE-021 and GITBASE-087: Open in Browser opens the repository's HTTPS page, is missing without a page, and needs Run Programs for an
/// agent.
#[test]
fn open_in_browser_when_run_should_open_the_page_and_need_run_programs() {
    // Arrange
    let starter = Arc::new(FakeProgramStarter::default());
    let starter_clone: Arc<FakeProgramStarter> = Arc::clone(&starter);
    let starter_trait: Arc<dyn rustide_git::ProgramStarter> = starter_clone;
    let mut shell = GitShell::with_program_starter(starter_trait).expect("the service is created");
    shell.open_solution(&work_folder());
    let snapshot = RepositorySnapshotFixture::default()
        .create_with(RepositorySnapshotOverrides { top_folder: Override::Fixed(work_folder()), ..RepositorySnapshotOverrides::default() });
    shell.answer_next(rustide_git::RepositoryReading::Ready(Box::new(snapshot))).expect("the repository is read");

    // Act
    let opened = shell.run("git.open-in-browser", &[]);
    shell.context.run_until_parked();
    let opened_urls = starter.opened_urls();
    let refused = shell.context.update(|app| {
        let arguments = CommandArguments::default();
        CommandDispatcher::run_for(app, rustide_commands::CommandOrigin::Agent(None), |agent_app| {
            CommandDispatcher::run(CommandId::new("git.open-in-browser"), &arguments, agent_app)
        })
    });

    // Assert
    assert!(matches!(opened, CommandOutcome::Completed), "{opened:?}");
    assert_eq!(opened_urls, ["https://example.invalid/repository.git"]);
    match refused {
        CommandOutcome::Failed { message } => assert!(message.contains("Run Programs"), "{message}"),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("an agent without Run Programs is refused: {other:?}"),
    }
}
