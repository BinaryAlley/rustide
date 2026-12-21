//! Integration tests for checking out, creating, renaming and deleting branches with the installed Git (specs/git/branches.md, GITBRANCH-020 to
//! GITBRANCH-054, GITBRANCH-070, GITBASE-060 to GITBASE-063, GITBASE-087).

use std::fs;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{CommandDispatcher, DISCARD_UNSAVED_WORK, StateRegistry};
use serde_json::{Value, json};

use crate::{
    branches_support::{
        branch, branch_dialog, branches, finish_all, finish_branch_reading, load_branches, message, message_text, repository_with_remote,
        repository_with_two_branches, shell_with_repository,
    },
    git_shell::{GitShell, field},
};

/// Returns the current branch of `repository` as Git says.
#[expect(clippy::expect_used, reason = "Git must answer the current branch, or the test that asks for it fails")]
fn current_branch(repository: &TestRepository) -> String {
    repository.git(["branch", "--show-current"]).expect("git works")
}

/// Returns the whole commit id of `reference` in `repository`, or why it is not there.
fn commit_of(repository: &TestRepository, reference: &str) -> Result<String, String> {
    repository.git(["rev-parse", "--verify", reference]).map_err(|error| error.to_string())
}

/// Returns the open question, or null when there is none.
fn question(shell: &GitShell) -> Value {
    let state = shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or(Value::Null);
    if state.get("id").is_none_or(Value::is_null) { Value::Null } else { state }
}

/// Answers the open question with `answer`.
fn answer(shell: &mut GitShell, answer: &str) -> CommandOutcome {
    let number = question(shell).get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Covers GITBRANCH-020, GITBRANCH-024 and GITBRANCH-070: checking out a local branch switches to it, closes the picker, shows no message, and the branch
/// list and repository state show the new branch.
#[test]
fn checkout_branch_when_the_branch_is_local_should_switch_and_close_the_picker() {
    // Arrange
    let repository = repository_with_two_branches();
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);

    // Act
    let outcome = shell.run("git.checkout-branch", &[("branch", "feature")]);
    finish_all(&mut shell);

    // Assert
    assert_eq!(current_branch(&repository), "feature");
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(field(&shell.repository(), "/branch"), Some(json!("feature")));
    assert_eq!(branches(&shell).get("isPickerOpen"), Some(&json!(false)));
    assert_eq!(branch(&branches(&shell), "feature").and_then(|branch| branch.get("isCurrent")), Some(&json!(true)));
    assert_eq!(message(&shell), Value::Null, "a success shows nothing in the message bar");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("feature\n"));
}

/// Covers GITBRANCH-021: uncommitted changes of another file are taken along, and nothing is asked in the message bar.
#[test]
fn checkout_branch_when_uncommitted_changes_are_not_in_the_way_should_take_them_along() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.write("other.txt", "kept\n").expect("the folder is writable");
    repository.git(["add", "other.txt"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "other"]).expect("git works");
    repository.git(["branch", "-f", "feature", "main"]).expect("git works");
    fs::write(repository.path("a.txt"), "changed\n").expect("the folder is writable");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);

    // Act
    shell.run("git.checkout-branch", &[("branch", "feature")]);
    finish_all(&mut shell);

    // Assert
    assert_eq!(current_branch(&repository), "feature");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("changed\n"));
    assert_eq!(message(&shell), Value::Null);
}

/// Covers GITBRANCH-022: when a change is in the way, Git refuses, nothing changes, and from stage 5 on the question offers to stash the changes,
/// reapply them or leave them, naming the branch (GITBRANCH-022, GITBRANCH-063).
#[test]
fn checkout_branch_when_changes_are_in_the_way_should_ask_about_stashing_them() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.write("a.txt", "uncommitted\n").expect("the folder is writable");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);

    // Act
    shell.run("git.checkout-branch", &[("branch", "feature")]);
    finish_all(&mut shell);

    // Assert
    assert_eq!(current_branch(&repository), "main");
    assert_eq!(fs::read_to_string(repository.path("a.txt")).ok().as_deref(), Some("uncommitted\n"));
    let shown = question(&shell);
    assert_eq!(shown.get("kind"), Some(&json!("git.checkout-with-changes")), "{shown}");
    assert_eq!(shown.get("title"), Some(&json!("Checkout 'feature'")), "{shown}");
    let answers: Vec<&str> = shown.get("answers").and_then(Value::as_array).into_iter().flatten().filter_map(|answer| answer.get("label")?.as_str()).collect();
    assert_eq!(answers, ["Stash and Reapply", "Stash and Leave", "Cancel"]);
    assert_eq!(message(&shell), Value::Null, "the question takes the place of a message");
}

/// Covers GITBRANCH-023: checking out a remote branch without a local one creates a local branch that follows it and switches to it.
#[test]
fn checkout_branch_when_the_branch_is_remote_and_no_local_branch_has_its_name_should_make_a_following_local_one() {
    // Arrange
    let repository = repository_with_remote();
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);

    // Act
    shell.run("git.checkout-branch", &[("branch", "origin/topic")]);
    finish_all(&mut shell);

    // Assert
    assert_eq!(current_branch(&repository), "topic");
    assert_eq!(repository.git(["rev-parse", "--abbrev-ref", "topic@{upstream}"]).ok().as_deref(), Some("origin/topic"));
    let state = branches(&shell);
    let topic = branch(&state, "topic").expect("the local branch is listed");
    assert_eq!(topic.get("follows"), Some(&json!("origin/topic")));
    assert_eq!(topic.get("isCurrent"), Some(&json!(true)));
}

/// Covers GITBRANCH-023: checking out a remote branch whose local name a branch has, and which that branch does not follow, opens the New Branch dialog
/// based on the remote branch.
#[test]
fn checkout_branch_when_a_local_branch_has_the_name_without_following_should_open_the_new_branch_dialog() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "main\n").expect("git works");
    repository.git(["checkout", "--quiet", "-b", "feature"]).expect("git works");
    repository.commit_file("a.txt", "feature\n").expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.git(["init", "--quiet", "--bare", "../remote.git"]).expect("git works");
    repository.git(["remote", "add", "origin", "../remote.git"]).expect("git works");
    repository.git(["push", "--quiet", "origin", "main"]).expect("git works");
    repository.git(["checkout", "--quiet", "feature"]).expect("git works");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);

    // Act
    let outcome = shell.run("git.checkout-branch", &[("branch", "origin/main")]);
    finish_all(&mut shell);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed, "no operation starts, the dialog opens");
    assert_eq!(current_branch(&repository), "feature");
    let dialog = branch_dialog(&shell);
    assert_eq!(dialog.get("kind"), Some(&json!("new")), "{dialog}");
    assert_eq!(dialog.get("basedOn"), Some(&json!("origin/main")));
    assert_eq!(dialog.get("isBaseRemote"), Some(&json!(true)));
    assert_eq!(branches(&shell).get("isPickerOpen"), Some(&json!(false)));
}

/// Covers GITBRANCH-023: checking out a remote branch whose local name a branch has, and that branch follows it, checks out that local branch.
#[test]
fn checkout_branch_when_a_local_branch_follows_the_remote_one_should_check_out_the_local_branch() {
    // Arrange
    let repository = repository_with_remote();
    repository.git(["checkout", "--quiet", "feature"]).expect("git works");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);

    // Act
    shell.run("git.checkout-branch", &[("branch", "origin/main")]);
    finish_all(&mut shell);

    // Assert
    assert_eq!(current_branch(&repository), "main");
    assert_eq!(branch_dialog(&shell), Value::Null);
}

/// Covers GITBRANCH-025: a branch checked out in another linked worktree cannot be checked out here, and Git's message says so.
#[test]
fn checkout_branch_when_a_linked_worktree_has_the_branch_should_show_gits_message() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.git(["worktree", "add", "--quiet", "../linked", "feature"]).expect("git works");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);

    // Act
    shell.run("git.checkout-branch", &[("branch", "feature")]);
    finish_all(&mut shell);

    // Assert
    assert_eq!(current_branch(&repository), "main");
    let shown = message(&shell);
    assert_eq!(shown.pointer("/kind"), Some(&json!("warning")), "{shown}");
    assert!(message_text(&shell).contains("already used by worktree") || shown.to_string().contains("already used by worktree"), "{shown}");
}

/// Covers GITBRANCH-040, GITBRANCH-042 and GITBRANCH-043: creating a branch at the current commit checks it out, keeps uncommitted changes and leaves the
/// server alone; creating one that is not checked out at another branch starts there.
#[test]
fn new_branch_when_given_a_name_should_make_and_check_it_out_or_start_at_the_base() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.write("a.txt", "dirty\n").expect("the folder is writable");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    shell.run("git.close-branch-picker", &[]);

    // Act
    let created = shell.run("git.new-branch", &[("name", "new-feature"), ("based-on", "main"), ("checkout", "true")]);
    finish_all(&mut shell);
    let branch_after_create = current_branch(&repository);
    let kept = fs::read_to_string(repository.path("a.txt")).ok();
    let main_commit = commit_of(&repository, "main").expect("main is there");
    let feature_commit = commit_of(&repository, "feature").expect("feature is there");
    shell.run("git.new-branch", &[("name", "from-feature"), ("based-on", "feature"), ("checkout", "false")]);
    finish_all(&mut shell);

    // Assert
    assert!(matches!(created, CommandOutcome::Started { .. }), "{created:?}");
    assert_eq!(branch_after_create, "new-feature");
    assert_eq!(kept.as_deref(), Some("dirty\n"));
    assert_eq!(current_branch(&repository), "new-feature", "the second branch is not checked out");
    assert_eq!(commit_of(&repository, "from-feature").ok().as_deref(), Some(feature_commit.as_str()));
    assert_ne!(main_commit, feature_commit);
    assert!(message(&shell).is_null(), "success shows nothing: {}", message(&shell));
}

/// Covers GITBRANCH-040 and GITBRANCH-041: the dialog opens without a name, validates the name while typing, turns spaces into hyphens, shows the track box
/// only for a remote base, ticks it when the names match, and closes after Create succeeds.
#[test]
fn new_branch_dialog_when_filled_with_commands_should_validate_show_track_and_create() {
    // Arrange
    let repository = repository_with_remote();
    let mut shell = shell_with_repository(&repository);
    shell.run("git.new-branch", &[]);
    finish_branch_reading(&mut shell);
    let opened = branch_dialog(&shell);

    // Act
    shell.run("git.set-branch-dialog-name", &[("name", "has space")]);
    let named = branch_dialog(&shell);
    shell.run("git.set-branch-dialog-name", &[("name", "feature")]);
    let duplicate = branch_dialog(&shell);
    shell.run("git.set-branch-dialog-name", &[("name", "made-here")]);
    shell.run("git.set-branch-dialog-base", &[("branch", "origin/topic")]);
    let based = branch_dialog(&shell);
    shell.run("git.set-branch-dialog-name", &[("name", "topic")]);
    shell.run("git.set-branch-dialog-base", &[("branch", "origin/topic")]);
    let matching = branch_dialog(&shell);
    shell.run("git.set-branch-dialog-name", &[("name", "made-here")]);
    shell.run("git.toggle-branch-dialog-track", &[]);
    let untracked = branch_dialog(&shell);
    shell.run("git.toggle-branch-dialog-checkout", &[]);
    let no_checkout = branch_dialog(&shell);
    let created = shell.run("git.new-branch", &[("name", "made-here"), ("based-on", "origin/topic"), ("checkout", "false")]);
    finish_all(&mut shell);
    let after = branch_dialog(&shell);

    // Assert
    assert_eq!(opened.get("name"), Some(&json!("")));
    assert_eq!(opened.get("isCreateEnabled"), Some(&json!(false)));
    assert_eq!(opened.get("isTrackVisible"), Some(&json!(false)));
    assert_eq!(named.get("name"), Some(&json!("has-space")));
    assert_eq!(named.get("isCreateEnabled"), Some(&json!(true)));
    assert_eq!(duplicate.get("isCreateEnabled"), Some(&json!(false)));
    assert_eq!(duplicate.get("message"), Some(&json!("A branch with this name exists already.")));
    assert_eq!(based.get("basedOn"), Some(&json!("origin/topic")));
    assert_eq!(based.get("isBaseRemote"), Some(&json!(true)));
    assert_eq!(based.get("isTrackVisible"), Some(&json!(true)));
    assert_eq!(based.get("isTrackChecked"), Some(&json!(false)), "the names differ");
    assert_eq!(matching.get("isTrackChecked"), Some(&json!(true)), "the names match");
    assert_eq!(untracked.get("isTrackChecked"), Some(&json!(true)));
    assert_eq!(no_checkout.get("isCheckoutChecked"), Some(&json!(false)));
    assert!(matches!(created, CommandOutcome::Started { .. }), "{created:?}");
    assert_eq!(after, Value::Null, "the dialog closes");
    assert_eq!(current_branch(&repository), "main", "it was not checked out");
    assert_eq!(commit_of(&repository, "made-here").ok().as_deref(), commit_of(&repository, "origin/topic").ok().as_deref());
}

/// Covers GITBRANCH-042 and GITBRANCH-022: a Create that Git refuses keeps the dialog open and shows why in the dialog, and Cancel closes it.
#[test]
fn new_branch_dialog_when_git_refuses_should_stay_open_and_show_its_message() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.write("a.txt", "dirty\n").expect("the folder is writable");
    let mut shell = shell_with_repository(&repository);
    shell.run("git.new-branch", &[]);
    finish_branch_reading(&mut shell);
    shell.run("git.set-branch-dialog-name", &[("name", "blocked")]);
    shell.run("git.set-branch-dialog-base", &[("branch", "feature")]);

    // Act
    shell.run("git.new-branch", &[("name", "blocked"), ("based-on", "feature"), ("checkout", "true")]);
    finish_all(&mut shell);
    let stayed = branch_dialog(&shell);
    let cancelled = shell.run("git.cancel-branch-dialog", &[]);
    let after = branch_dialog(&shell);

    // Assert
    assert_eq!(stayed.get("kind"), Some(&json!("new")), "{stayed}");
    let text = stayed.get("message").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("a.txt"), "{stayed}");
    assert_eq!(current_branch(&repository), "main");
    assert_eq!(cancelled, CommandOutcome::Completed);
    assert_eq!(after, Value::Null);
}

/// Covers GITBRANCH-050: Rename opens the dialog with the present name, turns spaces into hyphens, checks the name, notes the branch on the server and
/// renames only the local branch.
#[test]
fn rename_branch_when_asked_should_open_the_dialog_check_the_name_and_rename_locally() {
    // Arrange
    let repository = repository_with_remote();
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    shell.run("git.close-branch-picker", &[]);

    // Act
    shell.run("git.rename-branch", &[("branch", "main")]);
    let opened = branch_dialog(&shell);
    shell.run("git.set-branch-dialog-name", &[("name", "feature")]);
    let duplicate = branch_dialog(&shell);
    shell.run("git.set-branch-dialog-name", &[("name", "my main")]);
    let typed = branch_dialog(&shell);
    let renamed = shell.run("git.rename-branch", &[("branch", "main"), ("name", "trunk")]);
    finish_all(&mut shell);

    // Assert
    assert_eq!(opened.get("kind"), Some(&json!("rename")), "{opened}");
    assert_eq!(opened.get("branch"), Some(&json!("main")));
    assert_eq!(opened.get("name"), Some(&json!("main")));
    assert_eq!(opened.get("isRenameEnabled"), Some(&json!(true)));
    assert!(opened.get("note").and_then(Value::as_str).is_some_and(|note| note.contains("origin/main")), "{opened}");
    assert_eq!(duplicate.get("isRenameEnabled"), Some(&json!(false)));
    assert_eq!(typed.get("name"), Some(&json!("my-main")));
    assert!(matches!(renamed, CommandOutcome::Started { .. }), "{renamed:?}");
    assert_eq!(branch_dialog(&shell), Value::Null);
    assert_eq!(current_branch(&repository), "trunk");
    assert!(commit_of(&repository, "refs/heads/main").is_err(), "the old local branch is gone");
    assert!(commit_of(&repository, "refs/remotes/origin/main").is_ok(), "the branch on the server stays");
}

/// Covers GITBRANCH-052, GITBRANCH-054, GITBASE-060, GITBASE-061 to GITBASE-063: Delete asks with Cancel as the default, names the commits only the branch
/// has and the newest five, asks again when the branch moved, deletes it after the answer, and offers Undo which restores it at the same commit.
#[test]
fn delete_branch_when_asked_should_name_its_commits_ask_again_when_it_moved_delete_and_offer_undo() {
    // Arrange
    let repository = repository_with_two_branches();
    repository.git(["checkout", "--quiet", "feature"]).expect("git works");
    for number in 1..=6 {
        repository.commit_file(&format!("f{number}.txt"), "x\n").expect("git works");
    }
    let feature_commit = commit_of(&repository, "feature").expect("feature is there");
    let main_commit = commit_of(&repository, "main").expect("main is there");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    shell.run("git.close-branch-picker", &[]);

    // Act
    let asked = shell.run("git.delete-branch", &[("branch", "feature")]);
    let opened = question(&shell);
    let labels = opened
        .get("answers")
        .and_then(Value::as_array)
        .map(|answers| answers.iter().filter_map(|answer| answer.get("label").and_then(Value::as_str).map(str::to_owned)).collect::<Vec<_>>());
    // The branch moves while the question is open.
    repository.git(["branch", "-f", "feature", "main"]).expect("git works");
    shell.refresh();
    finish_all(&mut shell);
    let answered = answer(&mut shell, "delete");
    let asked_again = question(&shell);
    let still_there = commit_of(&repository, "feature").is_ok();
    let accepted = answer(&mut shell, "delete");
    finish_all(&mut shell);
    let deleted = commit_of(&repository, "feature").is_err();
    let after_delete = message(&shell);
    let restored = shell.run("git.restore-deleted-branch", &[]);
    finish_all(&mut shell);

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(opened.get("kind"), Some(&json!("git.delete-branch")));
    assert_eq!(opened.get("title"), Some(&json!("Delete Branch")));
    assert_eq!(labels, Some(vec!["Delete Branch and 7 Commits".to_owned(), "Cancel".to_owned()]));
    let answers = opened.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let cancel = answers.iter().find(|answer| answer.get("label") == Some(&json!("Cancel"))).cloned().unwrap_or_default();
    assert_eq!(cancel.get("isDefault"), Some(&json!(true)));
    assert_eq!(cancel.get("isWayOut"), Some(&json!(true)));
    assert_eq!(opened.get("itemCount"), Some(&json!(5)), "the five newest commits");
    let text = opened.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("feature") && text.contains('7'), "{opened}");
    assert!(matches!(answered, CommandOutcome::Asked { .. }), "the question is asked again: {answered:?}");
    assert!(still_there, "nothing is deleted while the facts differ");
    assert_eq!(asked_again.get("kind"), Some(&json!("git.delete-branch")), "the question comes again");
    let new_text = asked_again.get("question").and_then(Value::as_str).unwrap_or_default();
    assert!(new_text.contains("No commit is lost"), "{asked_again}");
    assert!(matches!(accepted, CommandOutcome::Completed), "{accepted:?}");
    assert!(deleted, "the branch is gone");
    assert_eq!(after_delete.pointer("/action/label"), Some(&json!("Undo")), "{after_delete}");
    assert_eq!(after_delete.pointer("/action/command"), Some(&json!("git.restore-deleted-branch")));
    assert!(message_text(&shell).contains("feature"), "{}", message_text(&shell));
    assert!(matches!(restored, CommandOutcome::Started { .. }), "{restored:?}");
    assert_eq!(commit_of(&repository, "feature").ok().as_deref(), Some(main_commit.as_str()));
    assert_ne!(feature_commit, main_commit);
    assert!(message_text(&shell).contains("restored"), "{}", message_text(&shell));
}

/// Covers GITBRANCH-052: Cancel deletes nothing and starts no operation.
#[test]
fn delete_branch_when_cancelled_should_delete_nothing() {
    // Arrange
    let repository = repository_with_two_branches();
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    shell.run("git.close-branch-picker", &[]);
    shell.run("git.delete-branch", &[("branch", "feature")]);

    // Act
    let cancelled = answer(&mut shell, "cancel");
    finish_all(&mut shell);

    // Assert
    assert_eq!(cancelled, CommandOutcome::Completed);
    let still_there = commit_of(&repository, "feature").is_ok();
    assert!(still_there);
    assert_eq!(question(&shell), Value::Null);
}

/// Covers the edge case of a repository without commits (GITBRANCH-040, GITBRANCH-071): the list is empty and New Branch says there are no commits yet.
#[test]
fn new_branch_when_there_are_no_commits_should_be_refused_and_the_list_empty() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    let mut shell = shell_with_repository(&repository);

    // Act
    let state = load_branches(&mut shell);
    let outcome = shell.run("git.new-branch", &[]);

    // Assert
    assert_eq!(state.get("branchCount"), Some(&json!(0)));
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("no commits")), "{outcome:?}");
    assert_eq!(branch_dialog(&shell), Value::Null);
}

/// Covers GITBRANCH-054: restoring without a deleted branch says there is none.
#[test]
fn restore_deleted_branch_when_nothing_was_deleted_should_be_refused() {
    // Arrange
    let repository = repository_with_two_branches();
    let mut shell = shell_with_repository(&repository);

    // Act
    let outcome = shell.run("git.restore-deleted-branch", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
}

/// Covers GITBASE-087 and GITBRANCH-070: the permissions that the branch commands need, and the refusal of an agent before anything happens.
#[test]
fn checkout_when_an_agent_runs_it_should_need_discard_unsaved_work_only_when_changes_could_be_touched() {
    // Arrange
    let repository = repository_with_two_branches();
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    shell.run("git.close-branch-picker", &[]);
    let arguments = CommandArguments::default().with("branch", "feature");
    let needs = |shown: &GitShell| {
        shown.context.read(|app| {
            let command = CommandDispatcher::command(app, CommandId::new("git.checkout-branch")).expect("the command is registered");
            CommandDispatcher::agent_needs(app, &command, &arguments).map(|needs| needs.iter().map(|permission| permission.name).collect::<Vec<_>>())
        })
    };
    let clean = needs(&shell);
    repository.write("a.txt", "changed\n").expect("the folder is writable");
    shell.refresh();
    finish_all(&mut shell);
    let changed = needs(&shell);

    // Act
    let refused = shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            CommandDispatcher::run(CommandId::new("git.checkout-branch"), &arguments, agent_app)
        })
    });
    let question_after = question(&shell);

    // Assert
    assert_eq!(clean, Ok(Vec::new()));
    assert_eq!(changed, Ok(vec![DISCARD_UNSAVED_WORK.name]));
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!(current_branch(&repository), "main");
    assert_eq!(question_after, Value::Null, "no question opens for a refused agent");
}
