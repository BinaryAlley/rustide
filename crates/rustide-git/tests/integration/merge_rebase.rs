//! Integration tests for merging and rebasing branches, and for checking out with changes in the way, with the installed Git (specs/git/branches.md,
//! GITBRANCH-022, GITBRANCH-060 to GITBRANCH-063, GITBRANCH-070, GITBASE-050, GITBASE-051, GITBASE-060, GITBASE-061, GITBASE-087, GITCONFLICT-002).

use std::fs;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{
    COMMIT_CHANGES_AFTER_MERGE, ChangeKind, ChangeSection, ChangedFile, GitOperation, RepositoryPath,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StateRegistry};
use serde_json::{Value, json};

use crate::{
    branches_support::load_branches,
    changes_window::ChangesWindow,
    git_shell::{GitShell, work_folder},
};

/// Opens the window on `repository`, whose service reads and writes with the installed Git.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn window_with_repository(repository: &TestRepository) -> ChangesWindow {
    let program = repository.program();
    let mut shell = GitShell::with_program(&program).expect("the service is created");
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    let mut window = ChangesWindow::new(shell).expect("the window opens");
    window.git.shell.finish_reading();
    load_branches(&mut window.git.shell);
    window.git.shell.run("git.close-branch-picker", &[]);
    window
}

/// Returns the open question's state, or the closed one when there is none.
fn question(changes: &ChangesWindow) -> Value {
    changes.git.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Returns the labels of the answers of the open question, in order.
fn answer_labels(changes: &ChangesWindow) -> Vec<String> {
    question(changes)
        .get("answers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("label")?.as_str().map(str::to_owned))
        .collect()
}

/// Returns whether the answer `label` of the open question is the default and the way out.
fn is_safe_default(changes: &ChangesWindow, label: &str) -> bool {
    let answers = question(changes).get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let matching: Vec<&Value> = answers.iter().filter(|entry| entry.get("label") == Some(&json!(label))).collect();
    !matching.is_empty()
        && matching.iter().all(|entry| entry.get("isDefault") == Some(&json!(true)) && entry.get("isWayOut") == Some(&json!(true)))
        && answers.iter().filter(|entry| entry.get("isDefault") == Some(&json!(true))).count() == 1
}

/// Gives the open question the answer `answer`.
fn answer(changes: &mut ChangesWindow, answer: &str) -> CommandOutcome {
    let number = question(changes).get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns the text of the message bar.
fn bar_text(changes: &ChangesWindow) -> String {
    changes.git.shell.repository().pointer("/message/text").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Returns the text of `name` in the repository, or `None` when there is no file.
fn read_file(repository: &TestRepository, name: &str) -> Option<String> {
    fs::read_to_string(repository.path(name)).ok()
}

/// Makes a repository whose `main` has one commit with `a.txt`.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn repository_with_main() -> TestRepository {
    let repository = TestRepository::new().expect("git works");
    repository.write("a.txt", "base\n").expect("the folder is writable");
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "base"]).expect("git works");
    repository
}

/// Creates the branch `name` at the current commit and checks it out.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn create_branch(repository: &TestRepository, name: &str) {
    repository.git(["checkout", "--quiet", "-b", name]).expect("git works");
}

/// Commits `text` into `name` with `message`.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn commit_file(repository: &TestRepository, name: &str, text: &str, message: &str) {
    repository.write(name, text).expect("the folder is writable");
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", message]).expect("git works");
}

/// Returns the current branch name.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn current_branch(repository: &TestRepository) -> String {
    repository.git(["rev-parse", "--abbrev-ref", "HEAD"]).expect("git works")
}

/// Returns the parent ids of `HEAD`, the first one first.
#[expect(clippy::expect_used, reason = "Git must work in the repository that the test makes, or the test cannot run")]
fn head_parents(repository: &TestRepository) -> Vec<String> {
    repository.git(["rev-list", "--parents", "-n", "1", "HEAD"]).expect("git works").split_whitespace().skip(1).map(str::to_owned).collect()
}

/// Returns whether `MERGE_HEAD` exists in the repository.
fn has_merge_head(repository: &TestRepository) -> bool {
    repository.git(["rev-parse", "--verify", "--quiet", "MERGE_HEAD"]).is_ok()
}

/// Covers GITBRANCH-060 and GITBASE-060: merging a branch that is ahead only moves the current branch forward, after a question that names both branches
/// with Merge and Cancel, Cancel being the default.
#[test]
fn merge_branch_when_the_branch_can_fast_forward_should_ask_first_and_only_move_forward() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "topic.txt", "topic\n", "topic");
    let topic_tip = repository.git(["rev-parse", "HEAD"]).expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    let main_before = repository.git(["rev-parse", "main"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act
    let asked = changes.run("git.merge-branch", &[("branch", "topic")]);
    let shown = question(&changes);
    let labels = answer_labels(&changes);
    let default_is_cancel = is_safe_default(&changes, "Cancel");
    let canceled = answer(&mut changes, "cancel");
    let after_cancel = repository.git(["rev-parse", "HEAD"]).expect("git works");
    changes.run("git.merge-branch", &[("branch", "topic")]);
    let confirmed = answer(&mut changes, "merge");
    changes.git.shell.finish_reading();

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(shown.get("kind"), Some(&json!("git.merge-branch")));
    assert_eq!(shown.get("title"), Some(&json!("Merge branches")));
    let text = shown.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("topic") && text.contains("main"), "both branches are named: {text}");
    assert_eq!(labels, ["Merge", "Cancel"]);
    assert!(default_is_cancel);
    assert!(matches!(canceled, CommandOutcome::Completed), "{canceled:?}");
    assert_eq!(after_cancel, main_before, "Cancel changes nothing");
    assert!(matches!(confirmed, CommandOutcome::Completed), "{confirmed:?}");
    assert_eq!(repository.git(["rev-parse", "HEAD"]).expect("git works"), topic_tip, "the branch moved forward");
    assert_eq!(head_parents(&repository).len(), 1, "no merge commit was made");
    assert_eq!(read_file(&repository, "topic.txt").as_deref(), Some("topic\n"));
}

/// Covers GITBRANCH-060 and GITBRANCH-063: diverged branches are merged with a merge commit, and uncommitted changes that are not in the way are left to
/// Git and go along.
#[test]
fn merge_branch_when_branches_diverged_should_make_a_merge_commit_and_leave_other_changes_alone() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "topic.txt", "topic\n", "topic");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    commit_file(&repository, "main.txt", "main\n", "main");
    let main_commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let topic_commit = repository.git(["rev-parse", "topic"]).expect("git works");
    repository.write("untouched.txt", "local\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.merge-branch", &[("branch", "topic")]);
    answer(&mut changes, "merge");
    changes.git.shell.finish_reading();
    let parents = head_parents(&repository);
    let message = repository.git(["log", "-1", "--format=%s"]).expect("git works");

    // Assert
    assert_eq!(parents.len(), 2, "a merge commit has two parents");
    assert!(parents.contains(&main_commit) && parents.contains(&topic_commit), "{parents:?}");
    assert!(message.contains("topic"), "Git's merge message names the branch: {message}");
    assert_eq!(read_file(&repository, "topic.txt").as_deref(), Some("topic\n"));
    assert_eq!(read_file(&repository, "untouched.txt").as_deref(), Some("local\n"), "the unrelated change stayed");
}

/// Covers GITBRANCH-060 and AGENTS.md rule 57: the setting "Commit changes after merge by default" is on by default, and when it is off the merge stops
/// before committing so that the merge commit can be made afterwards.
#[test]
fn merge_branch_when_the_setting_is_off_should_stop_before_committing() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "topic.txt", "topic\n", "topic");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    commit_file(&repository, "main.txt", "main\n", "main");
    let mut changes = window_with_repository(&repository);
    let registered = changes.git.shell.context.read(SettingsRegistry::settings).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    let default = changes.git.shell.context.read(|app| SettingsRegistry::get(app, &COMMIT_CHANGES_AFTER_MERGE));
    changes.git.shell.context.update(|app| SettingsRegistry::set(app, &COMMIT_CHANGES_AFTER_MERGE, false));

    // Act
    changes.run("git.merge-branch", &[("branch", "topic")]);
    answer(&mut changes, "merge");
    changes.git.shell.finish_reading();
    let ends = (has_merge_head(&repository), changes.git.shell.repository().pointer("/ongoingOperation/kind").cloned());
    let staged = changes.git.state("git.changed-files").get("files").and_then(Value::as_array).cloned().unwrap_or_default();

    // Assert
    assert!(registered.contains(&"git.commit-changes-after-merge"), "the setting is registered: {registered:?}");
    assert!(default, "on by default");
    assert_eq!(ends, (true, Some(json!("merge"))), "the merge waits for its commit");
    let has_topic = staged.iter().any(|file| file.get("path") == Some(&json!("topic.txt")) && file.get("section") == Some(&json!("staged")));
    assert!(has_topic, "the merged file is staged: {staged:?}");
}

/// Covers GITBRANCH-060, GITCONFLICT-001, GITCONFLICT-002 and GITCONFLICT-010: a merge that conflicts stops with the merge in progress, the file in Unmerged
/// Changes and a warning in the message bar.
#[test]
fn merge_branch_when_files_conflict_should_leave_the_merge_in_progress_with_conflicts() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "a.txt", "topic\n", "topic change");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    commit_file(&repository, "a.txt", "main\n", "main change");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.merge-branch", &[("branch", "topic")]);
    answer(&mut changes, "merge");
    changes.git.shell.finish_reading();
    let ongoing = changes.git.shell.repository().get("ongoingOperation").cloned().unwrap_or_default();
    let line = (changes.text("/commitsLine/text"), changes.field("/commitsLine/hasWarning"));
    let bar = (changes.git.shell.repository().pointer("/message/kind").cloned(), bar_text(&changes));
    let conflicts = changes.git.state("git.changed-files").get("files").and_then(Value::as_array).cloned().unwrap_or_default();

    // Assert
    assert_eq!(ongoing.get("kind"), Some(&json!("merge")));
    assert_eq!(ongoing.get("hasConflicts"), Some(&json!(true)));
    assert_eq!(line, ("Merge in progress with conflicts".to_owned(), Some(json!(true))));
    assert_eq!(bar.0, Some(json!("warning")));
    assert!(bar.1.contains("merge stopped with conflicts") && bar.1.contains("Unmerged Changes"), "{bar:?}");
    let has_conflict = conflicts.iter().any(|file| file.get("section") == Some(&json!("unmerged")) && file.get("path") == Some(&json!("a.txt")));
    assert!(has_conflict, "{conflicts:?}");
    assert!(changes.sections().contains(&"unmerged (1)".to_owned()), "{:?}", changes.sections());
}

/// Covers GITBRANCH-063: merging with uncommitted changes is left to Git, which refuses them with its message when they are in the way.
#[test]
fn merge_branch_when_changes_are_in_the_way_should_be_refused_by_git() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "a.txt", "topic\n", "topic change");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.write("a.txt", "local\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.merge-branch", &[("branch", "topic")]);
    answer(&mut changes, "merge");
    changes.git.shell.finish_reading();
    let bar = (changes.git.shell.repository().pointer("/message/kind").cloned(), bar_text(&changes));
    let details = changes.git.shell.repository().pointer("/message/details").and_then(Value::as_str).unwrap_or_default().to_owned();
    let after = (has_merge_head(&repository), read_file(&repository, "a.txt"), question(&changes).get("id").cloned());

    // Assert
    assert_eq!(bar.0, Some(json!("warning")));
    assert!(bar.1.contains("Could not merge"), "{bar:?}");
    assert!(bar.1.contains("would be overwritten") || details.contains("would be overwritten"), "{bar:?} / {details}");
    assert_eq!(after, (false, Some("local\n".to_owned()), Some(Value::Null)), "nothing changed and no further question opened");
}

/// Covers GITBRANCH-061 and GITBRANCH-070: rebasing puts the current branch's own commits on top of the other branch, after a question that names both
/// branches.
#[test]
fn rebase_onto_branch_when_the_branches_diverged_should_put_the_commits_on_top() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "topic.txt", "topic\n", "topic");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    commit_file(&repository, "main.txt", "main\n", "main");
    let main_commit = repository.git(["rev-parse", "HEAD"]).expect("git works");
    repository.git(["checkout", "--quiet", "topic"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act
    let asked = changes.run("git.rebase-onto-branch", &[("branch", "main")]);
    let shown = question(&changes);
    let labels = answer_labels(&changes);
    let default_is_cancel = is_safe_default(&changes, "Cancel");
    let confirmed = answer(&mut changes, "rebase");
    changes.git.shell.finish_reading();
    let parents = head_parents(&repository);
    let history = repository.git(["log", "--format=%s", "--reverse", "main..HEAD"]).expect("git works");

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(shown.get("kind"), Some(&json!("git.rebase-onto-branch")));
    assert_eq!(shown.get("title"), Some(&json!("Rebase Current Branch")));
    let text = shown.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("topic") && text.contains("main"), "both branches are named: {text}");
    assert_eq!(labels, ["Rebase", "Cancel"]);
    assert!(default_is_cancel);
    assert!(matches!(confirmed, CommandOutcome::Completed), "{confirmed:?}");
    assert_eq!(parents, vec![main_commit], "the topic commit sits on the main commit");
    assert_eq!(history, "topic");
    assert_eq!(current_branch(&repository), "topic");
    assert_eq!(read_file(&repository, "main.txt").as_deref(), Some("main\n"));
    assert_eq!(read_file(&repository, "topic.txt").as_deref(), Some("topic\n"));
}

/// Covers GITBRANCH-062: when commits of the current branch are already on the server, the question says that they will be replaced by new ones and that
/// pushing then needs force.
#[test]
fn rebase_onto_branch_when_commits_are_on_the_server_should_warn_that_they_are_replaced() {
    // Arrange
    let repository = repository_with_main();
    repository.git_in(repository.root(), ["init", "--bare", "--quiet", "remote.git"], b"").expect("git works");
    let remote = repository.root().join("remote.git").to_string_lossy().into_owned();
    repository.git(["remote", "add", "origin", &remote]).expect("git works");
    repository.git(["push", "--quiet", "-u", "origin", "main"]).expect("git works");
    repository.git(["branch", "topic"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.rebase-onto-branch", &[("branch", "topic")]);
    let shown = question(&changes);
    let text = shown.get("question").and_then(Value::as_str).unwrap_or_default().to_owned();
    answer(&mut changes, "cancel");

    // Assert
    assert_eq!(shown.get("kind"), Some(&json!("git.rebase-onto-branch")));
    assert!(text.contains("on the server"), "the warning names the server: {text}");
    assert!(text.contains("replaced by new ones") && text.contains("may still have the old ones"), "it says what happens: {text}");
    assert!(text.contains("force"), "and that pushing then needs force: {text}");
}

/// Covers GITBRANCH-061, GITCONFLICT-001 and GITCONFLICT-002: a rebase that conflicts stops in progress with the step, the file in Unmerged Changes and a
/// warning.
#[test]
fn rebase_onto_branch_when_files_conflict_should_stop_with_the_rebase_in_progress() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "a.txt", "topic\n", "topic change");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    commit_file(&repository, "a.txt", "main\n", "main change");
    repository.git(["checkout", "--quiet", "topic"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.rebase-onto-branch", &[("branch", "main")]);
    answer(&mut changes, "rebase");
    changes.git.shell.finish_reading();
    let ongoing = changes.git.shell.repository().get("ongoingOperation").cloned().unwrap_or_default();
    let line = (changes.text("/commitsLine/text"), changes.field("/commitsLine/hasWarning"));
    let bar = (changes.git.shell.repository().pointer("/message/kind").cloned(), bar_text(&changes));

    // Assert
    assert_eq!(ongoing.get("kind"), Some(&json!("rebase")));
    assert_eq!(ongoing.get("hasConflicts"), Some(&json!(true)));
    assert_eq!(ongoing.get("step"), Some(&json!(1)));
    assert_eq!(ongoing.get("stepCount"), Some(&json!(1)));
    assert_eq!(line, ("Rebase in progress (1 of 1) with conflicts".to_owned(), Some(json!(true))));
    assert_eq!(bar.0, Some(json!("warning")));
    assert!(bar.1.contains("rebase stopped with conflicts") && bar.1.contains("Unmerged Changes"), "{bar:?}");
}

/// Covers GITBRANCH-061 and GITBASE-050: rebasing asks about unsaved documents first, then its own question, and the rebase starts only after both.
#[test]
fn rebase_onto_branch_when_a_document_has_unsaved_changes_should_ask_about_it_first() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("topic".to_owned())),
        commit: Override::Fixed(Some("16908a2237807f041f596c456f4598b23adef5a6".to_owned())),
        files: Override::Fixed(vec![ChangedFile {
            path: RepositoryPath::from_bytes(b"a.txt".to_vec()),
            old_path: None,
            section: ChangeSection::Changes,
            kind: ChangeKind::Modified,
        }]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let document = shell.open_document(&work_folder().join("a.txt"));
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.context.run_until_parked();

    // Act
    let asked = shell.run("git.rebase-onto-branch", &[("branch", "main")]);
    let shown = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let number = shown.get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", "save")]);
    let second = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let second_number = second.get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &second_number), ("answer", "rebase")]);
    let started = shell.next_operation().map(|operation| operation.operation().clone());

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(shown.get("kind"), Some(&json!("git.save-before-rebase")));
    assert_eq!(shown.get("itemCount"), Some(&json!(1)));
    assert_eq!(second.get("kind"), Some(&json!("git.rebase-onto-branch")));
    assert!(matches!(&started, Some(GitOperation::Rebase { branch }) if branch == "main"), "the rebase starts after both answers: {started:?}");
}

/// Covers GITBRANCH-063 and GITBRANCH-022: rebasing with uncommitted changes is refused by Git, and the question offers Stash and Reapply, Stash and Leave
/// and Cancel; Stash and Leave keeps the changes in a stash and rebases.
#[test]
fn rebase_onto_branch_when_changes_are_in_the_way_should_offer_to_stash_and_leave_them() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "topic.txt", "topic\n", "topic");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.write("a.txt", "local change\n").expect("the folder is writable");
    let topic_commit = repository.git(["rev-parse", "topic"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act: confirm the rebase, see Git refuse and the question of GITBRANCH-022.
    changes.run("git.rebase-onto-branch", &[("branch", "topic")]);
    answer(&mut changes, "rebase");
    changes.git.shell.finish_reading();
    let second = question(&changes);
    let labels = answer_labels(&changes);
    let default_is_cancel = is_safe_default(&changes, "Cancel");
    let number = second.get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", "stash-leave")]);
    changes.git.shell.finish_reading();
    let status = repository.git(["status", "--porcelain"]).expect("git works");
    let stashes = repository.git(["stash", "list", "--format=%gs"]).expect("git works");
    let branch = current_branch(&repository);

    // Assert
    assert_eq!(second.get("kind"), Some(&json!("git.rebase-with-changes")));
    assert_eq!(second.get("title"), Some(&json!("Rebase onto 'topic'")));
    assert_eq!(labels, ["Stash and Reapply", "Stash and Leave", "Cancel"]);
    assert!(default_is_cancel);
    assert_eq!(second.get("itemCount"), Some(&json!(1)));
    assert_eq!(branch, "main");
    assert_eq!(repository.git(["rev-parse", "HEAD"]).expect("git works"), topic_commit, "the branch was rebased after stashing");
    assert_eq!(status, "", "the change was stashed away and left there");
    assert_eq!(stashes.lines().count(), 1, "Stash and Leave keeps the stash: {stashes}");
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("base\n"));
}

/// Covers GITBRANCH-063, GITBRANCH-022 and GITSTASH-021: Stash and Reapply applies the changes on the other branch and removes the temporary stash.
#[test]
fn rebase_onto_branch_when_stash_and_reapply_is_answered_should_rebase_and_apply_the_changes() {
    // Arrange
    let repository = repository_with_main();
    repository.write("a.txt", "one\ntwo\nthree\nfour\nfive\n").expect("the folder is writable");
    repository.git(["commit", "--quiet", "--all", "--message", "lines"]).expect("git works");
    create_branch(&repository, "topic");
    commit_file(&repository, "topic.txt", "topic\n", "topic");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.write("a.txt", "one\ntwo\nTHREE\nfour\nfive\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.rebase-onto-branch", &[("branch", "topic")]);
    answer(&mut changes, "rebase");
    changes.git.shell.finish_reading();
    let second = question(&changes);
    let number = second.get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", "stash-reapply")]);
    changes.git.shell.finish_reading();
    let status = repository.git(["status", "--porcelain"]).expect("git works");
    let stashes = repository.git(["stash", "list"]).expect("git works");
    let a_text = read_file(&repository, "a.txt");

    // Assert
    assert_eq!(second.get("kind"), Some(&json!("git.rebase-with-changes")));
    assert_eq!(current_branch(&repository), "main");
    assert!(a_text.as_deref().is_some_and(|text| text.contains("THREE")), "the change came back: {a_text:?}");
    assert_eq!(stashes, "", "the temporary stash is gone after it applied cleanly");
    assert!(status.contains("a.txt"), "and the change is in the working tree: {status}");
    assert_eq!(read_file(&repository, "topic.txt").as_deref(), Some("topic\n"));
}

/// Covers GITBRANCH-022 and GITBRANCH-063: rebasing with changes in the way offers Stash and Leave and Stash and Reapply, and Cancel leaves everything
/// as it was.
#[test]
fn rebase_onto_branch_when_the_changes_question_is_canceled_should_change_nothing() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "topic.txt", "topic\n", "topic");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.write("a.txt", "local change\n").expect("the folder is writable");
    let before = repository.git(["rev-parse", "HEAD"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.rebase-onto-branch", &[("branch", "topic")]);
    answer(&mut changes, "rebase");
    changes.git.shell.finish_reading();
    let second = question(&changes);
    let number = second.get("id").map_or_default(Value::to_string);
    let canceled = changes.run("window.answer-question", &[("question", &number), ("answer", "cancel")]);
    changes.git.shell.finish_reading();

    // Assert
    assert_eq!(second.get("kind"), Some(&json!("git.rebase-with-changes")));
    assert!(matches!(canceled, CommandOutcome::Completed), "{canceled:?}");
    assert_eq!(repository.git(["rev-parse", "HEAD"]).expect("git works"), before);
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("local change\n"));
    assert_eq!(repository.git(["stash", "list"]).expect("git works"), "");
}

/// Covers GITBRANCH-022 and GITBRANCH-020: checking out a branch when changes are in the way asks with Stash and Reapply, Stash and Leave and Cancel;
/// Stash and Leave checks the branch out and keeps the changes in a stash.
#[test]
fn checkout_branch_when_changes_are_in_the_way_should_offer_to_stash_and_leave_them() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "a.txt", "topic\n", "topic change");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.write("a.txt", "main\n").expect("the folder is writable");
    repository.git(["commit", "--quiet", "--all", "--message", "main change"]).expect("git works");
    repository.write("a.txt", "local\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    let started = changes.run("git.checkout-branch", &[("branch", "topic")]);
    changes.git.shell.finish_reading();
    let shown = question(&changes);
    let labels = answer_labels(&changes);
    let default_is_cancel = is_safe_default(&changes, "Cancel");
    let number = shown.get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", "stash-leave")]);
    changes.git.shell.finish_reading();
    let status = repository.git(["status", "--porcelain"]).expect("git works");
    let stashes = repository.git(["stash", "list"]).expect("git works");

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    assert_eq!(shown.get("kind"), Some(&json!("git.checkout-with-changes")));
    assert_eq!(shown.get("title"), Some(&json!("Checkout 'topic'")));
    let text = shown.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("in the way") && text.contains("topic"), "{text}");
    assert_eq!(labels, ["Stash and Reapply", "Stash and Leave", "Cancel"]);
    assert_eq!(shown.get("itemCount"), Some(&json!(1)));
    assert!(default_is_cancel);
    assert_eq!(current_branch(&repository), "topic");
    assert_eq!(status, "", "the working tree is clean");
    assert_eq!(stashes.lines().count(), 1, "the changes stay in a stash: {stashes}");
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("topic\n"));
}

/// Covers GITBRANCH-022 and GITSTASH-021: Stash and Reapply checks the branch out, applies the changes there and removes the temporary stash when they
/// fit.
#[test]
fn checkout_branch_when_stash_and_reapply_is_answered_should_apply_the_changes_on_the_other_branch() {
    // Arrange
    let repository = repository_with_main();
    repository.write("a.txt", "one\ntwo\nthree\nfour\nfive\n").expect("the folder is writable");
    repository.git(["commit", "--quiet", "--all", "--message", "lines"]).expect("git works");
    repository.write("a.txt", "one\ntwo\nthree\nfour\nfive\nmain\n").expect("the folder is writable");
    repository.git(["commit", "--quiet", "--all", "--message", "main change"]).expect("git works");
    create_branch(&repository, "topic");
    commit_file(&repository, "a.txt", "one\ntwo\nthree\nfour\nFIVE\nmain\n", "topic change");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.write("a.txt", "one\ntwo\nTHREE\nfour\nfive\nmain\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.checkout-branch", &[("branch", "topic")]);
    changes.git.shell.finish_reading();
    let shown = question(&changes);
    let number = shown.get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", "stash-reapply")]);
    changes.git.shell.finish_reading();
    let a_text = read_file(&repository, "a.txt");
    let stashes = repository.git(["stash", "list"]).expect("git works");

    // Assert
    assert_eq!(shown.get("kind"), Some(&json!("git.checkout-with-changes")));
    assert_eq!(current_branch(&repository), "topic");
    let text = a_text.unwrap_or_default();
    assert!(text.contains("THREE") && text.contains("FIVE"), "the changes were applied onto the branch: {text}");
    assert_eq!(stashes, "", "the temporary stash is removed after it applied cleanly");
}

/// Covers GITBRANCH-022, GITSTASH-022 and GITCONFLICT-031: when applying the changes on the other branch conflicts, the conflicts show in Unmerged
/// Changes and the stash stays.
#[test]
fn checkout_branch_when_stash_and_reapply_conflicts_should_keep_the_stash_and_show_conflicts() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "a.txt", "topic\n", "topic change");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.write("a.txt", "main\n").expect("the folder is writable");
    repository.git(["commit", "--quiet", "--all", "--message", "main change"]).expect("git works");
    repository.write("a.txt", "local\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.checkout-branch", &[("branch", "topic")]);
    changes.git.shell.finish_reading();
    let shown = question(&changes);
    let number = shown.get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", "stash-reapply")]);
    changes.git.shell.finish_reading();
    let bar = (changes.git.shell.repository().pointer("/message/kind").cloned(), bar_text(&changes));
    let line = changes.text("/commitsLine/text");
    let stashes = repository.git(["stash", "list"]).expect("git works");

    // Assert
    assert_eq!(current_branch(&repository), "topic");
    assert_eq!(line, "Conflicts to resolve");
    assert_eq!(bar.0, Some(json!("warning")));
    assert!(bar.1.contains("stash") && bar.1.contains("Unmerged Changes"), "the bar says the changes stay in the stash: {bar:?}");
    assert_eq!(stashes.lines().count(), 1, "the temporary stash stays when applying conflicted");
    assert!(changes.sections().contains(&"unmerged (1)".to_owned()), "{:?}", changes.sections());
}

/// Covers GITBRANCH-022: Cancel at the checkout question changes nothing.
#[test]
fn checkout_branch_when_the_question_is_canceled_should_stay_on_the_branch() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "a.txt", "topic\n", "topic change");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.write("a.txt", "main\n").expect("the folder is writable");
    repository.git(["commit", "--quiet", "--all", "--message", "main change"]).expect("git works");
    repository.write("a.txt", "local\n").expect("the folder is writable");
    let mut changes = window_with_repository(&repository);

    // Act
    changes.run("git.checkout-branch", &[("branch", "topic")]);
    changes.git.shell.finish_reading();
    let shown = question(&changes);
    let number = shown.get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", "cancel")]);
    changes.git.shell.finish_reading();

    // Assert
    assert_eq!(shown.get("kind"), Some(&json!("git.checkout-with-changes")));
    assert_eq!(current_branch(&repository), "main");
    assert_eq!(read_file(&repository, "a.txt").as_deref(), Some("local\n"));
    assert_eq!(repository.git(["stash", "list"]).expect("git works"), "");
}

/// Runs a command on behalf of an agent.
fn run_as_agent(app: &mut gpui::App, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
}

/// Covers GITBASE-087: agents need the permission Commit for merging and rebasing, and while it is off nothing runs and no question opens.
#[test]
fn merge_branch_and_rebase_onto_branch_when_an_agent_has_no_commit_permission_should_not_run() {
    // Arrange
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        branch: Override::Fixed(Some("main".to_owned())),
        commit: Override::Fixed(Some("16908a2237807f041f596c456f4598b23adef5a6".to_owned())),
        files: Override::Fixed(Vec::new()),
        ..RepositorySnapshotOverrides::default()
    });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");

    // Act
    let merge = shell.context.update(|app| run_as_agent(app, "git.merge-branch", &[("branch", "topic")]));
    let rebase = shell.context.update(|app| run_as_agent(app, "git.rebase-onto-branch", &[("branch", "topic")]));
    let shown = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    let started_nothing = shell.next_operation().is_none();

    // Assert
    for (outcome, case) in [(merge, "merge"), (rebase, "rebase")] {
        let message = if let CommandOutcome::Failed { message } = &outcome { message.clone() } else { String::new() };
        assert!(message.contains("Commit") && message.contains("This did not run"), "case: {case}: {outcome:?}");
    }
    assert_eq!(shown.get("id"), Some(&Value::Null), "no question opens");
    assert!(started_nothing);
}

/// Covers GITBRANCH-020: checking out a branch with no changes in the way needs no question and switches.
#[test]
fn checkout_branch_when_nothing_is_in_the_way_should_switch_without_a_question() {
    // Arrange
    let repository = repository_with_main();
    create_branch(&repository, "topic");
    commit_file(&repository, "topic.txt", "topic\n", "topic");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    let mut changes = window_with_repository(&repository);

    // Act
    let outcome = changes.run("git.checkout-branch", &[("branch", "topic")]);
    changes.git.shell.finish_reading();
    let shown = changes.git.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(current_branch(&repository), "topic");
    assert_eq!(shown.get("id"), Some(&Value::Null), "no question was asked");
    assert_eq!(read_file(&repository, "topic.txt").as_deref(), Some("topic\n"));
}
