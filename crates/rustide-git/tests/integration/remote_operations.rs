//! Integration tests for exchanging commits with a server (specs/git/fetch-pull-push.md, GITREMOTE-030 to GITREMOTE-050, and
//! specs/git/shared-behavior.md, GITBASE-030 to GITBASE-042, GITBASE-084, GITBASE-087): fetch, pull, push, sync, force push and tags, against
//! local bare repositories.

use std::{
    collections::BTreeSet,
    fs, io,
    net::TcpListener,
    path::{Path, PathBuf},
    thread,
};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::git_shell::GitShell;

/// The setting that allows a force push (GITREMOTE-043).
const ALLOW_FORCE_PUSH: Setting<bool> = Setting { name: "git.allow-force-push", default: false, description: "Allow forcing a push to a server branch." };

/// Returns a repository with one commit `a.txt` holding "line\n" on `main`.
fn repository_with_initial_commit() -> io::Result<TestRepository> {
    let repository = TestRepository::new()?;
    repository.commit_file("a.txt", "line\n")?;
    Ok(repository)
}

/// Creates a bare repository `name.git` beside the repository, returns its path, and points the repository at it as `origin`.
pub(crate) fn add_bare_remote(repository: &TestRepository, name: &str) -> io::Result<PathBuf> {
    let path = repository.root().join(format!("{name}.git"));
    fs::create_dir_all(&path)?;
    repository.git_in(&path, ["init", "--bare", "--quiet"], b"")?;
    repository.git_in(&path, ["symbolic-ref", "HEAD", "refs/heads/main"], b"")?;
    repository.git(["remote", "add", name, &url_of(&path)])?;
    repository.git(["push", "--quiet", "--set-upstream", name, "main"]).map(drop)?;
    Ok(path)
}

/// Returns the repository's remote URL for a folder on this computer.
fn url_of(path: &Path) -> String {
    if cfg!(windows) { format!("file:///{}", path.to_string_lossy().replace('\\', "/")) } else { format!("file://{}", path.to_string_lossy()) }
}

/// Clones `remote` into a folder `name` beside the repository and returns its path.
fn clone_remote(repository: &TestRepository, remote: &Path, name: &str) -> io::Result<PathBuf> {
    let path = repository.root().join(name);
    repository.git_in(repository.root(), ["clone", "--quiet", "-b", "main", &url_of(remote), name], b"")?;
    Ok(path)
}

/// Writes `text` to `name` in `folder`, creating folders, commits all changes there and pushes `main` when `push` is true.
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

/// Returns the field of an answer of the open question with `label`.
fn answer_field(shell: &GitShell, label: &str, field: &str) -> Option<Value> {
    question(shell).get("answers")?.as_array()?.iter().find(|answer| answer.get("label") == Some(&json!(label)))?.get(field).cloned()
}

/// Runs a command as an agent without permissions turned on.
fn run_as_agent(shell: &mut GitShell, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
    })
}

/// Returns the branch names on the bare repository `remote`.
fn remote_branches(repository: &TestRepository, remote: &Path) -> Vec<String> {
    repository.git_in(remote, ["for-each-ref", "--format=%(refname:short)", "refs/heads"], b"").map_or_default(|text| text.lines().map(str::to_owned).collect())
}

/// Covers GITREMOTE-030 and GITCHANGES-022: fetch brings a new commit of another clone, updates the incoming count and says what came.
#[test]
fn fetch_when_the_server_has_a_new_commit_should_count_it_and_say_so() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "changed elsewhere\n", "elsewhere", true).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    let outcome = shell.run("git.fetch", &[]);
    shell.finish_reading();

    // Assert
    let state = shell.repository();
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(bar_text(&shell), "Fetched from origin: 1 new commit for main.");
    assert_eq!(state.get("incomingCount"), Some(&json!(1_u64)));
    assert_eq!(state.get("outgoingCount"), Some(&json!(0_u64)));
}

/// Covers GITREMOTE-030: fetch with nothing new says so and contacts no one while the state is only read.
#[test]
fn fetch_when_the_server_has_nothing_new_should_say_nothing_new() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    add_bare_remote(&repository, "origin").expect("git works");
    let mut shell = shell_for(&repository);
    let before = shell.repository();

    // Act
    shell.run("git.fetch", &[]);
    shell.finish_reading();

    // Assert
    assert_eq!(before.get("incomingCount"), Some(&json!(0_u64)), "reading contacts no server");
    assert_eq!(bar_text(&shell), "Fetched from origin: nothing new.");
}

/// Covers GITREMOTE-031, GITREMOTE-070 and GITREMOTE-010: Fetch from names a remote, and an agent may fetch without any permission.
#[test]
fn fetch_when_an_agent_runs_it_should_start_without_a_permission_and_a_named_remote() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    repository.git(["remote", "add", "backup", &url_of(&remote)]).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    let outcome = run_as_agent(&mut shell, "git.fetch", &[("remote", "backup")]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(bar_text(&shell).starts_with("Fetched from backup"), "bar: {}", bar_text(&shell));
}

/// Covers GITREMOTE-032: pull brings the server's commit into the branch by merging.
#[test]
fn pull_when_the_server_is_ahead_should_merge_the_new_commit() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    let outcome = shell.run("git.pull", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("from elsewhere\n"));
    let state = shell.repository();
    assert_eq!((state.get("incomingCount"), state.get("outgoingCount")), (Some(&json!(0_u64)), Some(&json!(0_u64))));
    assert_eq!(state.pointer("/ongoingOperation"), Some(&Value::Null));
}

/// Covers GITREMOTE-032 and GITREMOTE-033: pull rebases when `pull.rebase` says so, keeping the local commit on top.
#[test]
fn pull_when_pull_rebase_is_set_should_rebase_the_local_commit() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
    repository.git(["config", "pull.rebase", "true"]).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    shell.run("git.pull", &[]);
    shell.finish_reading();

    // Assert
    let merges = repository.git(["rev-list", "--merges", "--count", "HEAD"]).expect("git works");
    let subjects = repository.git(["log", "--format=%s", "-2", "HEAD"]).expect("git works");
    assert_eq!(merges, "0", "a rebase makes no merge commit");
    assert_eq!(subjects, "local\nelsewhere");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("from elsewhere\n"));
    assert_eq!(fs::read_to_string(repository.path("b.txt")).ok().as_deref(), Some("local work\n"));
}

/// Covers GITREMOTE-034 and GITCONFLICT-002: a pull that meets conflicts is a result, not a failure, and shows the message and the sections.
#[test]
fn pull_when_both_sides_changed_the_same_file_should_stop_with_conflicts() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    commit_in(&repository, &repository.folder(), "a.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    let outcome = shell.run("git.pull", &[]);
    shell.finish_reading();

    // Assert
    let state = shell.repository();
    let number = if let CommandOutcome::Started { operation } = outcome { Some(operation) } else { None };
    let result = number.and_then(|number| shell.operation(number)).and_then(|operation| operation.get("result").cloned());
    assert_eq!(result, Some(json!("succeeded")), "a stop with conflicts is not a failure");
    assert_eq!(bar_text(&shell), "Pull stopped: 1 file has conflicts.");
    assert_eq!(state.pointer("/ongoingOperation/kind"), Some(&json!("merge")));
    assert_eq!(state.pointer("/fileCounts/unmerged"), Some(&json!(1_u64)));
    assert_eq!(state.pointer("/fileCounts/conflicts"), None);
}

/// Covers GITREMOTE-033: pull with uncommitted changes in the way refuses and names the files to commit or undo.
#[test]
fn pull_when_changes_are_in_the_way_should_say_they_must_be_committed_or_undone() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    repository.write("a.txt", "unsaved work\n").expect("the folder is writable");
    let mut shell = shell_for(&repository);
    let before = fs::read_to_string(repository.path("a.txt")).ok();

    // Act
    shell.run("git.pull", &[]);
    shell.finish_reading();

    // Assert
    let text = bar_text(&shell);
    assert!(text.contains("commit") && text.contains("undone") && text.contains("a.txt"), "{text}");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok(), before);
    assert_eq!(shell.repository().pointer("/ongoingOperation"), Some(&Value::Null));
}

/// Covers GITREMOTE-040 and GITREMOTE-041: push sends the local commit, says where it went, and creates and follows a branch the server does not have.
#[test]
fn push_when_the_server_has_no_branch_yet_should_create_it_and_follow_it() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    repository.git(["checkout", "--quiet", "-b", "feature/cart-total"]).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "new work\n", "cart total", false).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    let outcome = shell.run("git.push", &[]);
    shell.finish_reading();

    // Assert
    let state = shell.repository();
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(bar_text(&shell), "Pushed feature/cart-total to origin.");
    assert!(remote_branches(&repository, &remote).contains(&"feature/cart-total".to_owned()));
    assert_eq!(state.pointer("/followedBranch/name"), Some(&json!("origin/feature/cart-total")));
    assert_eq!(state.pointer("/outgoingCount"), Some(&json!(0_u64)));
}

/// Covers GITREMOTE-041: Push uses the remote that the user's configuration names for pushing.
#[test]
fn push_when_configuration_names_a_push_remote_should_send_there() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let origin = add_bare_remote(&repository, "origin").expect("git works");
    let backup = repository.root().join("backup.git");
    fs::create_dir_all(&backup).expect("the folder is writable");
    repository.git_in(&backup, ["init", "--bare", "--quiet"], b"").expect("git works");
    repository.git(["remote", "add", "backup", &url_of(&backup)]).expect("git works");
    repository.git(["config", "remote.pushDefault", "backup"]).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local work", false).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    let outcome = shell.run("git.push", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let on_backup = repository.git_in(&backup, ["log", "--format=%s", "main"], b"").expect("git works");
    let on_origin = repository.git_in(&origin, ["log", "--format=%s", "main"], b"").expect("git works");
    assert!(on_backup.contains("local work"), "{on_backup}");
    assert!(!on_origin.contains("local work"), "origin is not the push remote: {on_origin}");
    assert_eq!(bar_text(&shell), "Pushed main to backup.");
}

/// Covers GITREMOTE-042 and GITREMOTE-072: a push the server refuses opens the Push failed dialog as a question, and Pull then Push brings both sides together.
#[test]
fn push_when_the_server_is_ahead_should_offer_pull_then_push_and_do_it() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    shell.run("git.push", &[]);
    shell.finish_reading();
    let opened = question(&shell);
    let answers = ["Pull then Push", "Pull", "Cancel"].map(|label| has_answer(&shell, label));
    let default_button = answers[0].then(|| answer_field(&shell, "Pull then Push", "isDefault"));
    answer(&mut shell, "pull-then-push");

    // Assert
    assert_eq!(opened.get("title"), Some(&json!("Git - Push failed")), "{opened}");
    assert_eq!(answers, [true; 3]);
    assert_eq!(default_button, Some(Some(json!(true))));
    assert!(!has_answer(&shell, "Force Push"), "force push is off at first");
    assert_eq!(question(&shell).get("id"), Some(&Value::Null), "the question closed");
    let messages = repository.git(["log", "--format=%s", "origin/main"]).expect("git works");
    assert!(messages.contains("elsewhere") && messages.contains("local"), "both commits are on the server: {messages}");
    let state = shell.repository();
    assert_eq!((state.get("incomingCount"), state.get("outgoingCount")), (Some(&json!(0_u64)), Some(&json!(0_u64))));
}

/// Covers GITREMOTE-042: Pull in the dialog pulls only, and Cancel changes nothing.
#[test]
fn push_when_the_server_is_ahead_and_pull_or_cancel_is_chosen_should_do_only_that() {
    for (given, is_pulled) in [("pull", true), ("cancel", false)] {
        // Arrange
        let repository = repository_with_initial_commit().expect("git works");
        let remote = add_bare_remote(&repository, "origin").expect("git works");
        let other = clone_remote(&repository, &remote, "Other").expect("git works");
        commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
        commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
        let mut shell = shell_for(&repository);
        shell.run("git.push", &[]);
        shell.finish_reading();

        // Act
        answer(&mut shell, given);

        // Assert
        let has_local = repository.git_in(&remote, ["log", "--format=%s", "main"], b"").is_ok_and(|log| log.lines().any(|line| line == "local"));
        let local_has_other = GitProgramLog::has_commit(&repository, "main", "elsewhere");
        assert_eq!(local_has_other, is_pulled, "case: {given}");
        assert!(!has_local, "nothing was pushed: {given}");
        assert_eq!(question(&shell).get("id"), Some(&Value::Null), "case: {given}");
    }
}

/// Reads what commits a branch reaches.
struct GitProgramLog;

impl GitProgramLog {
    /// Returns whether `branch` reaches a commit with `subject`.
    fn has_commit(repository: &TestRepository, branch: &str, subject: &str) -> bool {
        repository.git(["log", "--format=%s", branch]).is_ok_and(|log| log.lines().any(|line| line == subject))
    }
}

/// Covers GITREMOTE-043, GITREMOTE-044, GITREMOTE-070 and GITREMOTE-072: force push is disabled until the setting is on, then asks with the branch, remote and
/// commits that disappear with their authors.
#[test]
fn force_push_when_allowed_should_ask_with_the_commits_that_disappear_and_replace_the_server_branch() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let base = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    // The server's commit was part of the branch some time ago, and the branch no longer has it.
    repository.git(["fetch", "origin"]).expect("git works");
    repository.git(["merge", "--ff-only", "--quiet", "origin/main"]).expect("git works");
    repository.git(["reset", "--hard", "--quiet", &base]).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_for(&repository);
    let disabled_at_first = !shell.is_enabled("git.force-push");

    // Act
    let refused_while_off = shell.run("git.force-push", &[]);
    shell.context.update(|app| SettingsRegistry::set(app, &ALLOW_FORCE_PUSH, true));
    let enabled_after = shell.is_enabled("git.force-push");
    let asked = shell.run("git.force-push", &[]);
    let question = question(&shell);
    let listed = question.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let answers = ["Force Push", "Cancel"].map(|label| has_answer(&shell, label));
    answer(&mut shell, "force-push");

    // Assert
    assert!(disabled_at_first, "force push is off at first");
    assert!(matches!(refused_while_off, CommandOutcome::Failed { .. }), "a disabled command does not run: {refused_while_off:?}");
    assert!(enabled_after, "the setting switches it on");
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert!(question.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("main") && text.contains("origin")), "{question}");
    assert!(listed.iter().any(|item| item.to_string().contains("elsewhere") && item.to_string().contains("Ada Example")), "{listed:?}");
    assert_eq!(answers, [true; 2]);
    let on_server = repository.git_in(&remote, ["log", "--format=%s", "main"], b"").expect("git works");
    assert!(on_server.contains("local") && !on_server.contains("elsewhere"), "{on_server}");
}

/// Covers GITREMOTE-042 and GITREMOTE-043: with force push allowed, Force Push takes the place of Pull in the refused push dialog.
#[test]
fn push_when_the_server_is_ahead_and_force_push_is_allowed_should_offer_force_push_in_place_of_pull() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_for(&repository);
    shell.context.update(|app| SettingsRegistry::set(app, &ALLOW_FORCE_PUSH, true));

    // Act
    shell.run("git.push", &[]);
    shell.finish_reading();

    // Assert
    assert_eq!(question(&shell).get("title"), Some(&json!("Git - Push failed")));
    assert!(has_answer(&shell, "Pull then Push") && has_answer(&shell, "Force Push") && has_answer(&shell, "Cancel"));
    assert!(!has_answer(&shell, "Pull"), "Force Push takes the place of Pull");
}

/// Covers GITREMOTE-044: a force push that finds the server branch changed since the last fetch refuses with Git's message.
#[test]
fn force_push_when_the_server_moved_since_the_fetch_should_refuse_and_leave_it() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_for(&repository);
    shell.context.update(|app| SettingsRegistry::set(app, &ALLOW_FORCE_PUSH, true));
    commit_in(&repository, &other, "a.txt", "from a third place\n", "third", true).expect("git works");

    // Act
    shell.run("git.force-push", &[]);
    answer(&mut shell, "force-push");

    // Assert
    let on_server = repository.git_in(&remote, ["log", "--format=%s", "main"], b"").expect("git works");
    assert!(on_server.contains("third") && !on_server.contains("local"), "{on_server}");
    let text = bar_text(&shell);
    assert!(text.contains("Could not force push") || text.contains("Could not push"), "{text}");
}

/// Covers GITREMOTE-046: Push All Tags sends the tags the server does not have, and names a tag that differs on the server.
#[test]
fn push_tags_when_a_tag_differs_should_be_refused_and_named() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    repository.git(["tag", "v1"]).expect("git works");
    let mut shell = shell_for(&repository);
    shell.run("git.push-tags", &[]);
    shell.finish_reading();
    let pushed = repository.git_in(&remote, ["tag"], b"").expect("git works");

    // Act
    drop(shell);
    commit_in(&repository, &repository.folder(), "a.txt", "changed\n", "changed", false).expect("git works");
    repository.git(["tag", "-f", "v1"]).expect("git works");
    let mut shell_again = shell_for(&repository);
    shell_again.run("git.push-tags", &[]);
    shell_again.finish_reading();

    // Assert
    assert_eq!(pushed.trim(), "v1");
    let text = bar_text(&shell_again);
    assert!(text.contains("v1"), "the bar names the differing tag: {text}");
}

/// Covers GITREMOTE-050: Sync pulls and then pushes as one operation, and pushes nothing when the pull stops with conflicts.
#[test]
fn sync_when_the_sides_diverged_without_conflicts_should_pull_and_push() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    let outcome = shell.run("git.sync", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let messages = repository.git(["log", "--format=%s", "origin/main"]).expect("git works");
    assert!(messages.contains("elsewhere") && messages.contains("local"), "{messages}");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("from elsewhere\n"));
}

/// Covers GITREMOTE-050: when the pull part stops with conflicts, nothing is pushed and the message says so.
#[test]
fn sync_when_the_pull_meets_conflicts_should_push_nothing_and_say_so() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    commit_in(&repository, &repository.folder(), "a.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    shell.run("git.sync", &[]);
    shell.finish_reading();

    // Assert
    let on_server = repository.git(["log", "--format=%s", "origin/main"]).expect("git works");
    assert!(!on_server.contains("local"), "nothing was pushed: {on_server}");
    let text = bar_text(&shell);
    assert!(text.contains("Pull stopped: 1 file has conflicts.") && text.contains("pushed"), "{text}");
}

/// Covers GITREMOTE-072 and GITBASE-087: an agent may not pull, push or sync until the permission is on, and nothing changes.
#[test]
fn run_when_an_agent_pulls_pushes_or_syncs_without_permission_should_refuse_and_name_it() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    add_bare_remote(&repository, "origin").expect("git works");
    let mut shell = shell_for(&repository);
    let cases: [(&str, &[&str]); 3] = [("git.pull", &["Commit"]), ("git.push", &["Push"]), ("git.sync", &["Commit", "Push"])];

    for (command, permissions) in cases {
        // Act
        let outcome = run_as_agent(&mut shell, command, &[]);

        // Assert
        match outcome {
            CommandOutcome::Failed { message } => {
                assert!(message.contains("did not run"), "case: {command}: {message}");
                for permission in permissions {
                    assert!(message.contains(permission), "case: {command}: {message}");
                }
            }
            other @ (CommandOutcome::Completed
            | CommandOutcome::Started { .. }
            | CommandOutcome::Asked { .. }
            | CommandOutcome::NotImplemented { .. }
            | CommandOutcome::Unknown) => panic!("case: {command}: {other:?}"),
        }
    }
}

/// Covers GITREMOTE-072: with the permissions turned on, an agent's push runs and shows in the message bar.
#[test]
fn push_when_an_agent_has_the_permissions_should_run_and_show_in_the_bar() {
    // Arrange
    let repository = repository_with_initial_commit().expect("git works");
    add_bare_remote(&repository, "origin").expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "agent work\n", "agent", false).expect("git works");
    let mut shell = shell_for(&repository);
    let arguments = CommandArguments::default();
    shell.switch_on(&["Push"]);
    let outcome = shell.context.update(|app| {
        let permissions: BTreeSet<&'static str> = ["Push"].into_iter().collect();
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), permissions, |agent_app| {
            CommandDispatcher::run(CommandId::new("git.push"), &arguments, agent_app)
        })
    });
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(bar_text(&shell), "Pushed main to origin.");
}

/// Covers GITBASE-040, GITBASE-041 and GITBASE-036: Git fails instead of asking in a terminal, the bar says a helper or key is needed, and no secret shows.
#[test]
fn fetch_when_the_server_asks_for_credentials_should_fail_without_prompting_and_redact_the_secret() {
    // Arrange
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port can be bound");
    let port = listener.local_addr().expect("the listener has an address").port();
    let _server = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            use std::io::{Read as _, Write as _};
            let mut buffer = [0_u8; 2048];
            let _is_read = stream.read(&mut buffer);
            let _is_written =
                stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"test\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    });
    let repository = repository_with_initial_commit().expect("git works");
    let address = format!("http://ada:s3cret@127.0.0.1:{port}/shop.git");
    repository.git(["remote", "add", "protected", &address]).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    shell.run("git.fetch", &[("remote", "protected")]);
    shell.finish_reading();

    // Assert
    let state = shell.repository();
    let message = bar_text(&shell);
    let details = state.pointer("/message/details").and_then(Value::as_str).unwrap_or_default();
    assert!(message.contains("helper") || message.contains("SSH key"), "the bar says what to set up: {message}");
    assert!(message.contains("Could not fetch"), "the bar says what failed: {message}");
    assert!(!state.to_string().contains("s3cret"), "no secret in the state: {state}");
    assert!(!details.contains("s3cret"), "no secret in the details: {details}");
    let remotes = shell.context.read(|app| StateRegistry::read(app, "git.remotes")).unwrap_or_default();
    assert!(remotes.to_string().contains("***@127.0.0.1"), "{remotes}");
    assert!(!remotes.to_string().contains("s3cret"), "{remotes}");
}

/// Covers GITBASE-041: Git ran with terminal prompts switched off, so it failed instead of waiting for an answer.
#[test]
fn fetch_when_the_server_asks_for_credentials_should_not_wait_for_a_prompt() {
    // Arrange
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port can be bound");
    let port = listener.local_addr().expect("the listener has an address").port();
    let _server = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            use std::io::{Read as _, Write as _};
            let mut buffer = [0_u8; 2048];
            let _is_read = stream.read(&mut buffer);
            let _is_written =
                stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"test\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    });
    let repository = repository_with_initial_commit().expect("git works");
    let address = format!("http://127.0.0.1:{port}/shop.git");
    repository.git(["remote", "add", "protected", &address]).expect("git works");
    let mut shell = shell_for(&repository);

    // Act
    shell.run("git.fetch", &[("remote", "protected")]);
    shell.finish_reading();

    // Assert
    let state = shell.repository();
    let details = state.pointer("/message/details").and_then(Value::as_str).unwrap_or_default();
    assert!(details.contains("terminal prompts disabled") || details.contains("could not read Username"), "{details}");
    assert!(bar_text(&shell).contains("Could not fetch"), "{}", bar_text(&shell));
    assert!(shell.context.read(StatusMessage::text).to_string().len() < 1000);
}
