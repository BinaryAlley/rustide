//! Behavior tests from the sweep of Git stages 3, 4 and 5: branches, stashes, remotes, conflicts, questions and the status bar
//! (specs/git/branches.md, specs/git/fetch-pull-push.md, specs/git/conflicts.md, specs/git/shared-behavior.md, specs/git/status-bar.md,
//! specs/git/git-changes.md).

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{AppContext as _, Modifiers, TestAppContext, VisualTestContext};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{
    Branch, BranchList, BranchListing, ChangeKind, ChangeSection, GitOperation, OngoingOperation, OngoingOperationKind, OperationOutcome, OperationReport,
    RepositoryPath, RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, SolutionService, StateRegistry, StatusMessage, register_shell_states};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{
    branches_support::{branch_dialog, load_branches, message, message_text, shell_with_repository},
    changes_window::{in_conflict, snapshot_with, staged},
    git_shell::{GitShell, PAUSE, changed, work_folder, work_path},
    git_window::GitWindow,
    remote_operations::add_bare_remote,
};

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

/// Makes a repository whose `main` has one commit with `a.txt`.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn repository_with_main() -> TestRepository {
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "base\n").expect("git works");
    repository
}

/// Returns a snapshot on `main` in [`work_folder`].
fn snapshot_main() -> RepositorySnapshot {
    RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns the open question's state, or the closed one when there is none.
fn question(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Gives the open question the answer `given`.
fn answer(shell: &mut GitShell, given: &str) -> CommandOutcome {
    let number = question(shell).get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", given)])
}

/// Returns the ids of the answers of the question `state`, in order.
fn answer_ids(state: &Value) -> Vec<String> {
    state.get("answers").and_then(Value::as_array).into_iter().flatten().filter_map(|entry| entry.get("id")?.as_str().map(str::to_owned)).collect()
}

/// Returns the labels of the answers of the question `state`, in order.
fn answer_labels(state: &Value) -> Vec<String> {
    state.get("answers").and_then(Value::as_array).into_iter().flatten().filter_map(|entry| entry.get("label")?.as_str().map(str::to_owned)).collect()
}

/// Returns the window of the dialog beside the main window `git`, once it has drawn.
fn dialog_window(git: &mut GitWindow) -> Option<VisualTestContext> {
    let main = git.window.update(|window, _| window.window_handle());
    let handle = git.shell.context.windows().into_iter().find(|handle| *handle != main)?;
    let dialog = VisualTestContext::from_window(handle, &git.shell.context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Clicks the middle of the element `selector` of `window`.
fn click(window: &mut VisualTestContext, selector: &'static str) -> bool {
    let Some(bounds) = window.debug_bounds(selector) else { return false };
    window.simulate_click(bounds.center(), Modifiers::none());
    window.run_until_parked();
    true
}

/// Covers GITBRANCH-060 and GITBRANCH-070: merging a branch that is not in the repository is refused before any question opens.
#[test]
fn merge_branch_when_the_branch_does_not_exist_should_refuse_without_asking() {
    // Arrange
    let mut shell = GitShell::with_snapshot(&snapshot_main()).expect("the repository is read");

    // Act
    let outcome = shell.run("git.merge-branch", &[("branch", "no-such-branch")]);
    let opened = question(&shell);
    let operation = shell.next_operation();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "the command refuses: {outcome:?}");
    assert!(opened.get("id").is_none_or(Value::is_null), "no question opens for a branch that is not there: {opened}");
    assert!(operation.is_none(), "nothing starts");
}

/// Covers GITBRANCH-061 and GITBRANCH-070: rebasing onto an argument that looks like a Git option is refused before any question opens.
#[test]
fn rebase_onto_branch_when_the_branch_looks_like_an_option_should_refuse_without_asking() {
    // Arrange
    let mut shell = GitShell::with_snapshot(&snapshot_main()).expect("the repository is read");

    // Act
    let outcome = shell.run("git.rebase-onto-branch", &[("branch", "--exec=touch marker.txt")]);
    let opened = question(&shell);
    let operation = shell.next_operation();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "the command refuses the option-like name: {outcome:?}");
    assert!(opened.get("id").is_none_or(Value::is_null), "no question opens for an option-like name: {opened}");
    assert!(operation.is_none(), "Git is never called with the argument");
}

/// Covers GITBRANCH-053, GITBRANCH-070 and GITBASE-061: deleting a branch of a server that the repository does not have, or whose name looks like an
/// option, is refused before any question opens.
#[test]
fn delete_branch_when_a_remote_branch_is_unknown_or_like_an_option_should_refuse_without_asking() {
    for name in ["origin/no-such-branch", "origin/--force"] {
        // Arrange
        let mut shell = GitShell::with_snapshot(&snapshot_main()).expect("the repository is read");

        // Act
        let outcome = shell.run("git.delete-branch", &[("branch", name)]);
        let opened = question(&shell);
        let operation = shell.next_operation();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {name}: the command refuses: {outcome:?}");
        assert!(opened.get("id").is_none_or(Value::is_null), "case: {name}: no question opens: {opened}");
        assert!(operation.is_none(), "case: {name}: nothing starts");
    }
}

/// Covers the edge case of branches.md and GITBRANCH-060: when a tag and a branch have the same name, merging the branch merges the branch, not the tag.
#[test]
fn merge_branch_when_a_tag_has_the_same_name_should_merge_the_branch() {
    // Arrange
    let repository = repository_with_main();
    repository.git(["tag", "topic"]).expect("git works");
    repository.git(["checkout", "--quiet", "-b", "topic"]).expect("git works");
    repository.commit_file("topic.txt", "topic\n").expect("git works");
    let topic_tip = repository.git(["rev-parse", "HEAD"]).expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    let mut shell = shell_with_repository(&repository);

    // Act
    let asked = shell.run("git.merge-branch", &[("branch", "topic")]);
    let answered = answer(&mut shell, "merge");
    shell.finish_reading();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert!(matches!(answered, CommandOutcome::Completed), "{answered:?}");
    assert_eq!(repository.git(["rev-parse", "HEAD"]).expect("git works"), topic_tip, "the branch was merged, not the tag of the same name");
    assert_eq!(fs::read_to_string(repository.path("topic.txt")).ok().as_deref(), Some("topic\n"));
}

/// Covers GITREMOTE-030: fetching into a repository without commits yet counts the new commit instead of failing on the missing HEAD.
#[test]
fn fetch_when_the_repository_has_no_commits_yet_should_count_the_new_commit() {
    // Arrange
    let source = TestRepository::new().expect("git works");
    source.commit_file("a.txt", "a\n").expect("git works");
    let bare = source.root().join("origin.git");
    fs::create_dir_all(&bare).expect("the folder is writable");
    source.git_in(&bare, ["init", "--bare", "--quiet"], b"").expect("git works");
    source.git_in(&bare, ["symbolic-ref", "HEAD", "refs/heads/main"], b"").expect("git works");
    source.git(["remote", "add", "origin", &url_of(&bare)]).expect("git works");
    source.git(["push", "--quiet", "--set-upstream", "origin", "main"]).expect("git works");
    let repository = TestRepository::new().expect("git works");
    repository.git(["remote", "add", "origin", &url_of(&bare)]).expect("git works");
    let mut shell = shell_with_repository(&repository);

    // Act
    let outcome = shell.run("git.fetch", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(message_text(&shell), "Fetched from origin: 1 new commit for main.");
}

/// Covers GITREMOTE-030: while a commit is checked out, a fetch counts each new commit once even though the remote has both a symbolic HEAD and the branch.
#[test]
fn fetch_when_a_commit_is_checked_out_should_count_each_new_commit_once() {
    // Arrange
    let repository = repository_with_main();
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    repository.git(["remote", "set-head", "origin", "main"]).expect("git works");
    repository.git(["checkout", "--quiet", "--detach", "main"]).expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "b.txt", "other\n", "other", true).expect("git works");
    let mut shell = shell_with_repository(&repository);

    // Act
    shell.run("git.fetch", &[]);
    shell.finish_reading();

    // Assert
    assert_eq!(message_text(&shell), "Fetched from origin: 1 new commit.");
}

/// Covers GITCONFLICT-022, GITBASE-051 and GITBASE-063: saving a conflicted document that was edited and then replacing it asks about the replacement after
/// the save, because the saved file differs from the one the conflict arose with.
#[test]
fn keep_current_when_the_conflicted_file_was_saved_first_should_ask_before_replacing_it() {
    // Arrange
    let path = RepositoryPath::from_bytes(b"a.txt".to_vec());
    let mut hashes = BTreeMap::new();
    hashes.insert(path, 7_u64);
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        files: Override::Fixed(vec![in_conflict("a.txt")]),
        conflict_hashes: Override::Fixed(hashes),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let document = shell.open_document(&work_path("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.context.run_until_parked();
    let shown = work_path("a.txt").to_string_lossy().into_owned();

    // Act
    let asked = shell.run("git.keep-current", &[("path", &shown)]);
    let first_kind = question(&shell).get("kind").and_then(Value::as_str).map(str::to_owned);
    let answered = answer(&mut shell, "save");
    shell.context.run_until_parked();
    let after = question(&shell);
    let second_kind = after.get("kind").and_then(Value::as_str).map(str::to_owned);
    let started = shell.next_operation().is_some();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(first_kind.as_deref(), Some("git.save-before-take-side"));
    assert_eq!(answered, CommandOutcome::Completed);
    assert_eq!(second_kind.as_deref(), Some("git.replace-conflicted-file"), "the saved edit is asked about before it is replaced: {after}");
    assert!(!started, "nothing is replaced while the question is open");
}

/// Covers GITBRANCH-050 and GITBRANCH-071: when the branch list arrives after the Rename dialog opened, the dialog notes the branch on the server.
#[test]
fn rename_branch_when_the_branch_list_arrives_after_the_dialog_opens_should_note_the_branch_on_the_server() {
    // Arrange
    let snapshot = snapshot_main();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

    // Act
    let outcome = shell.run("git.rename-branch", &[("branch", "main")]);
    let opened = branch_dialog(&shell);
    let read = shell.reader.next_branch_read().expect("the branches are read for the dialog");
    let listed = Branch {
        name: "main".to_owned(),
        is_remote: false,
        commit_id: "aaaa".to_owned(),
        date: "2026-12-19T10:30:00+00:00".to_owned(),
        author: "Ada Example <ada@example.invalid>".to_owned(),
        message: "A commit".to_owned(),
        follows: Some("origin/main".to_owned()),
        outgoing: Some(0),
        incoming: Some(0),
    };
    let answered = read.answer(BranchListing::Ready(Box::new(BranchList { branches: vec![listed], unique_commits: BTreeMap::default() })));
    shell.context.run_until_parked();
    let after = branch_dialog(&shell);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert!(answered, "the dialog wants the branch list");
    assert_eq!(opened.get("follows"), Some(&Value::Null), "the list was not there when the dialog opened");
    assert_eq!(after.get("follows"), Some(&json!("origin/main")), "the dialog learns what the branch follows: {after}");
    assert!(after.get("note").and_then(Value::as_str).is_some_and(|note| note.contains("origin/main")), "{after}");
}

/// Covers GITBASE-087 and GITBRANCH-052: a local branch whose name begins with a remote's name still needs Commit, not Push, for an agent to delete it.
#[test]
fn delete_branch_when_an_agent_deletes_a_local_branch_named_like_a_remote_should_ask_with_commit_permission() {
    // Arrange
    let repository = repository_with_main();
    add_bare_remote(&repository, "origin").expect("git works");
    repository.git(["branch", "origin/topic"]).expect("git works");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    shell.run("git.close-branch-picker", &[]);
    let arguments = CommandArguments::default().with("branch", "origin/topic");

    // Act
    shell.switch_on(&["Commit"]);
    let outcome = shell.context.update(|app| {
        let permissions: BTreeSet<&'static str> = ["Commit"].into_iter().collect();
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), permissions, |agent_app| {
            CommandDispatcher::run(CommandId::new("git.delete-branch"), &arguments, agent_app)
        })
    });

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "the local branch needs only Commit: {outcome:?}");
}

/// Covers GITREMOTE-060: changing only the fetching address in Edit makes pushing use the new address as well, since the third address was not changed.
#[test]
fn edit_remote_when_only_the_fetch_address_is_changed_should_use_it_for_pushing_too() {
    // Arrange
    let snapshot = snapshot_with(Vec::new());
    let mut git = GitWindow::new(GitShell::with_snapshot(&snapshot).expect("the repository is read")).expect("the window opens");
    git.shell.run("git.manage-remotes", &[]);
    git.shell.context.run_until_parked();
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    let new_address = "https://example.invalid/mirror.git";

    // Act
    let selected = click(&mut dialog, "remotes-row-origin");
    let editing = click(&mut dialog, "remotes-edit-button");
    dialog.simulate_keystrokes("tab");
    dialog.simulate_keystrokes("ctrl-a");
    dialog.simulate_input(new_address);
    let saved = click(&mut dialog, "remotes-save-button");
    let operation = git.shell.next_operation().map(|started| started.operation().clone());

    // Assert
    assert!(selected, "the remote row is selected");
    assert!(editing, "Edit opens the form");
    assert!(saved, "Save starts the change");
    let (fetch_address, push_address) = match operation {
        Some(GitOperation::EditRemote { fetch_address, push_address, .. }) => (fetch_address, push_address),
        other => panic!("the edit starts with the new address: {other:?}"),
    };
    assert_eq!(fetch_address, new_address);
    assert!(push_address.as_deref().is_none_or(|push| push == new_address), "the untouched push address follows the second: {push_address:?}");
}

/// Covers GITREMOTE-032: pull rebases when `pull.rebase` is the valid Git boolean `on`, not only when it is `true`.
#[test]
fn pull_when_pull_rebase_is_on_should_rebase_the_local_commit() {
    // Arrange
    let repository = repository_with_main();
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    commit_in(&repository, &repository.folder(), "b.txt", "local work\n", "local", false).expect("git works");
    repository.git(["config", "pull.rebase", "on"]).expect("git works");
    let mut shell = shell_with_repository(&repository);

    // Act
    let outcome = shell.run("git.pull", &[]);
    shell.finish_reading();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let merges = repository.git(["rev-list", "--merges", "--count", "HEAD"]).expect("git works");
    let subjects = repository.git(["log", "--format=%s", "-2", "HEAD"]).expect("git works");
    assert_eq!(merges, "0", "a rebase makes no merge commit");
    assert_eq!(subjects, "local\nelsewhere");
}

/// Covers GITCHANGES-037, GITCHANGES-039 and GITREMOTE-050: Commit and Sync whose pull stops with conflicts made its commit, so the commit's message is
/// taken out of the box and the bar says the commit was created.
#[test]
fn commit_and_sync_when_the_pull_stops_with_conflicts_should_empty_the_message_box() {
    // Arrange
    let repository = repository_with_main();
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    repository.write("a.txt", "local work\n").expect("the folder is writable");
    let mut shell = shell_with_repository(&repository);
    shell.run("git.set-commit-message", &[("text", "Add local")]);

    // Act
    let outcome = shell.run("git.commit-and-sync", &[]);
    shell.finish_reading();
    let subject = repository.git(["log", "--format=%s", "-1"]).expect("git works");
    let state = shell.repository();
    let remaining = shell.commit_message();
    let bar = message_text(&shell);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(subject.trim(), "Add local", "the commit was made before the pull");
    assert_eq!(state.pointer("/ongoingOperation/kind"), Some(&json!("merge")), "the pull stopped in a merge");
    assert!(bar.contains("commit was created"), "the bar says the commit was made: {bar}");
    assert_eq!(remaining, "", "the message of the made commit is taken out of the box");
}

/// Covers GITCONFLICT-021: staging a conflicted file that still holds conflict markers asks with "Stage Anyway" and "Cancel" instead of staging it at once.
#[test]
fn stage_when_a_conflicted_file_holds_markers_should_ask_and_offer_stage_anyway() {
    // Arrange
    let repository = repository_with_main();
    let remote = add_bare_remote(&repository, "origin").expect("git works");
    let other = clone_remote(&repository, &remote, "Other").expect("git works");
    commit_in(&repository, &other, "a.txt", "from elsewhere\n", "elsewhere", true).expect("git works");
    commit_in(&repository, &repository.folder(), "a.txt", "local work\n", "local", false).expect("git works");
    let mut shell = shell_with_repository(&repository);
    shell.run("git.pull", &[]);
    shell.finish_reading();
    let path = repository.path("a.txt").to_string_lossy().into_owned();
    let content = fs::read_to_string(repository.path("a.txt")).unwrap_or_default();

    // Act
    let outcome = shell.run("git.stage", &[("path", &path)]);
    let opened = question(&shell);
    let labels = answer_labels(&opened);
    shell.finish_reading();

    // Assert
    assert!(content.contains("<<<<<<<"), "the pull left markers in the file: {content}");
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "Stage asks first: {outcome:?}");
    assert!(labels.iter().any(|label| label == "Stage Anyway"), "the question offers Stage Anyway: {opened}");
    assert!(labels.iter().any(|label| label == "Cancel"), "the question offers Cancel: {opened}");
}

/// Covers GITBASE-013: saving a document whose file lies inside a folder that holds only ignored files starts no read.
#[test]
fn saving_when_a_document_in_an_ignored_folder_is_saved_should_start_no_read() {
    // Arrange
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        files: Override::Fixed(Vec::new()),
        ignored_folders: Override::Fixed(vec![RepositoryPath::from_bytes(b"src/bin".to_vec())]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let document = shell.open_document(&work_path("src/bin/generated.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.context.run_until_parked();

    // Act
    document.update(&mut shell.context, |view, context| view.set_dirty(false, context));
    shell.context.run_until_parked();
    shell.pass(PAUSE);
    let read = shell.next_read();

    // Assert
    assert!(read.is_none(), "a save inside an ignored folder starts no read");
}

/// Covers GITCONFLICT-002: the warning of a merge that stopped with conflicts goes away once the conflicts are resolved outside Rustide and the state is read.
#[test]
fn merge_branch_when_conflicts_are_resolved_outside_should_take_the_conflict_message_away() {
    // Arrange
    let repository = repository_with_main();
    repository.git(["checkout", "--quiet", "-b", "topic"]).expect("git works");
    commit_in(&repository, &repository.folder(), "a.txt", "topic\n", "topic", false).expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    commit_in(&repository, &repository.folder(), "a.txt", "main\n", "main", false).expect("git works");
    let mut shell = shell_with_repository(&repository);
    let asked = shell.run("git.merge-branch", &[("branch", "topic")]);
    answer(&mut shell, "merge");
    shell.finish_reading();
    let before = message_text(&shell);

    // Act
    repository.write("a.txt", "resolved\n").expect("the folder is writable");
    repository.git(["add", "a.txt"]).expect("git works");
    repository.git(["commit", "--quiet", "--no-edit"]).expect("git works");
    shell.refresh();
    shell.finish_reading();
    let after = message(&shell);

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert!(before.contains("conflict"), "the merge stopped with an advisory: {before}");
    assert!(after.is_null() || after.pointer("/text").and_then(Value::as_str).is_none_or(str::is_empty), "the advisory goes with the conflicts: {after}");
}

/// Covers GITBASE-062: the question before deleting a branch offers only the action and Cancel, and asking again offers the same, with no "do not ask again".
#[test]
fn delete_branch_question_when_asked_again_should_offer_no_do_not_ask_again() {
    // Arrange
    let repository = repository_with_main();
    repository.git(["branch", "feature"]).expect("git works");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    shell.run("git.close-branch-picker", &[]);

    // Act
    let asked = shell.run("git.delete-branch", &[("branch", "feature")]);
    let first = question(&shell);
    let first_ids = answer_ids(&first);
    let labels = answer_labels(&first);
    let cancelled = answer(&mut shell, "cancel");
    let asked_again = shell.run("git.delete-branch", &[("branch", "feature")]);
    let second = question(&shell);
    let second_ids = answer_ids(&second);

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert!(matches!(asked_again, CommandOutcome::Asked { .. }), "{asked_again:?}");
    assert_eq!(first_ids, ["delete", "cancel"]);
    assert_eq!(second_ids, first_ids, "asking again offers the same answers");
    assert_eq!(cancelled, CommandOutcome::Completed);
    assert!(
        labels.iter().all(|label| !label.to_lowercase().contains("again") && !label.to_lowercase().contains("remember")),
        "no answer offers to stop asking: {labels:?}"
    );
}

/// Covers GITBAR-015 and GITBASE-031: a fetch that takes long names itself at the left of the status bar, and the text goes back to what it was when the
/// operation ends.
#[test]
fn status_bar_when_a_fetch_takes_long_should_name_it_and_put_the_text_back() {
    // Arrange
    let snapshot = snapshot_main();
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.context.update(|app| StatusMessage::set(app, "Ready"));
    let outcome = shell.run("git.fetch", &[]);

    // Act
    shell.pass(Duration::from_millis(600));
    let named = shell.context.read(StatusMessage::text).to_string();
    let ended = shell.end_next_operation(
        OperationOutcome::Reported { report: OperationReport::Fetched { remote: "origin".to_owned(), branch: Some("main".to_owned()), new_commits: 0 } },
        &snapshot,
    );
    let after = shell.context.read(StatusMessage::text).to_string();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(named.to_lowercase().contains("fetch"), "the status bar names the fetch: {named:?}");
    assert_eq!(after, "Ready", "the text goes back when the operation ends");
    assert!(ended.is_ok(), "the operation ends: {ended:?}");
}

/// Covers GITBAR-020: without the Git feature nothing contributes its items to the status bar through the extension point.
#[test]
fn status_bar_when_the_git_feature_is_absent_should_show_no_git_items() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let state = context.update(|app| {
        app.set_global(StatusMessage::default());
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let solution = app.new(|_| SolutionService::new(host));
        register_shell_states(app, &solution).expect("the shell states are registered");
        StateRegistry::read(app, "shell.status-bar").unwrap_or_default()
    });

    // Assert
    assert!(state.get("items").is_none_or(Value::is_null), "no items are shown without the Git feature: {state}");
}

/// Covers GITCONFLICT-004: while a merge is in progress, checking out, making, renaming and deleting a branch are disabled, and so are merge, rebase and
/// the stash commands.
#[test]
fn ongoing_operation_when_a_merge_is_in_progress_should_disable_branch_merge_rebase_and_stash_commands() {
    // Arrange
    let operation = OngoingOperation { kind: OngoingOperationKind::Merge, step: None, current: "main".to_owned(), incoming: "topic".to_owned() };
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        ongoing_operation: Override::Fixed(Some(operation)),
        files: Override::Fixed(vec![changed("b.txt", ChangeSection::Staged, ChangeKind::Modified)]),
        ..RepositorySnapshotOverrides::default()
    });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let commands = ["git.checkout-branch", "git.new-branch", "git.rename-branch", "git.delete-branch", "git.merge-branch", "git.rebase-onto-branch"];

    // Act
    let enabled: Vec<(&str, bool)> = commands.iter().map(|id| (*id, shell.is_enabled(id))).collect();

    // Assert
    assert!(enabled.iter().all(|(_, is_enabled)| !is_enabled), "all are disabled while a merge is in progress: {enabled:?}");
}

/// Covers GITBASE-097: refreshing without a solution is refused with a message, and a first read that ends without a result shows the repository as
/// unreadable until the next read gives one.
#[test]
fn refresh_without_a_solution_should_fail_and_an_ended_first_read_should_show_unreadable() {
    // Arrange
    let mut without_solution = GitShell::new().expect("the service is created");
    let snapshot = snapshot_main();
    let mut ended = GitShell::new().expect("the service is created");

    // Act
    let refused = without_solution.refresh();
    let no_read = without_solution.next_read().is_none();
    ended.open_solution(&snapshot.top_folder);
    drop(ended.next_read().expect("the first read starts"));
    ended.context.run_until_parked();
    let unreadable = ended.repository().pointer("/status").cloned();
    ended.refresh();
    let answered = ended.answer_next(RepositoryReading::Ready(Box::new(snapshot)));

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if !message.is_empty()), "{refused:?}");
    assert!(no_read, "there is nothing to read without a solution");
    assert_eq!(unreadable, Some(json!("unreadable")), "not knowing is not shown as anything else");
    assert!(answered.is_ok(), "refresh reads again: {answered:?}");
    assert_eq!(ended.repository().pointer("/status"), Some(&json!("ready")));
}

/// Covers GITCONFLICT-004: the stash commands are disabled while a merge is in progress, also with a changed file that would otherwise be stashable.
#[test]
fn ongoing_operation_when_a_merge_is_in_progress_should_disable_stash_commands() {
    // Arrange
    let operation = OngoingOperation { kind: OngoingOperationKind::Merge, step: None, current: "main".to_owned(), incoming: "topic".to_owned() };
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        ongoing_operation: Override::Fixed(Some(operation)),
        files: Override::Fixed(vec![staged("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

    // Act
    let enabled = ["git.stash-all", "git.stash-all-keep-staged"].map(|id| shell.is_enabled(id));

    // Assert
    assert_eq!(enabled, [false, false]);
}
