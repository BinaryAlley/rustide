//! Integration tests for the dialog for the name and e-mail address of commits (specs/git/shared-behavior.md, GITBASE-043 and GITBASE-096):
//! first by command and without a window, as automation uses it, then with its keys and buttons in a window.

use std::{collections::BTreeSet, fs};

use gpui::{Bounds, KeyDownEvent, Keystroke, Modifiers, Pixels, VisualTestContext, px, size};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome, PermissionNeed};
use rustide_git::{
    COMMIT, ChangeKind, ChangeSection, ChangedFile, CommitScope, FailureReason, GitMessage, GitOperation, GitVersion, IdentityScope, OperationOutcome,
    RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
    register_git_changes_window,
};
use rustide_testkit::Override;
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, StateRegistry, to_color};
use serde_json::{Value, json};

use crate::{
    git_shell::{GitShell, changed, field, work_folder, work_path},
    git_window::GitWindow,
};

/// The command that opens the dialog when no commit was refused.
const OPEN: &str = "git.open-identity-dialog";

/// The command that puts a name in the dialog.
const SET_NAME: &str = "git.set-identity-name";

/// The command that puts an e-mail address in the dialog.
const SET_EMAIL: &str = "git.set-identity-email";

/// The command that chooses where Git keeps the identity.
const SET_SCOPE: &str = "git.set-identity-scope";

/// The command of Save and Commit.
const CONFIRM: &str = "git.confirm-identity";

/// The command of Cancel.
const CANCEL: &str = "git.cancel-identity";

/// The outcome of an operation that makes no commit.
const DONE: OperationOutcome = OperationOutcome::Succeeded { commit: None };

/// Returns a repository with these files and nothing in progress.
fn snapshot_of(files: Vec<ChangedFile>) -> RepositorySnapshot {
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(files),
        ..RepositorySnapshotOverrides::default()
    })
}

/// A file that was changed and not staged.
fn modified() -> ChangedFile {
    changed("a.txt", ChangeSection::Changes, ChangeKind::Modified)
}

/// A file that was changed and staged.
fn staged() -> ChangedFile {
    changed("b.txt", ChangeSection::Staged, ChangeKind::Modified)
}

/// Returns the shell with `snapshot` read and `message` in the message box.
///
/// # Errors
///
/// Returns why it could not be set up.
fn shell_with(snapshot: &RepositorySnapshot, message: &str) -> Result<GitShell, String> {
    let mut shell = GitShell::with_snapshot(snapshot)?;
    shell.run("git.set-commit-message", &[("text", message)]);
    Ok(shell)
}

/// Returns the state `git.identity`, null while the dialog is closed.
fn identity(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "git.identity")).unwrap_or_default()
}

/// Returns the text of the message bar, or an empty one when it is closed.
fn bar_text(shell: &GitShell) -> String {
    field(&shell.repository(), "/message/text").and_then(|text| text.as_str().map(str::to_owned)).unwrap_or_default()
}

/// Returns why a command did not run, or an empty text when it did.
fn refusal(outcome: &CommandOutcome) -> String {
    if let CommandOutcome::Failed { message } = outcome { message.clone() } else { String::new() }
}

/// Returns the number of the operation that was started, if one was.
fn number(outcome: &CommandOutcome) -> Option<u64> {
    if let CommandOutcome::Started { operation } = outcome { Some(*operation) } else { None }
}

/// Returns how a commit fails when Git does not know who its author is.
fn unknown_author() -> OperationOutcome {
    OperationOutcome::Failed {
        reason: FailureReason::UnknownAuthor,
        message: GitMessage::from_output(b"Author identity unknown\n\n*** Please tell me who you are.\n"),
    }
}

/// Starts `command` and ends its operation because Git does not know the author, which opens the dialog.
///
/// # Errors
///
/// Returns why the operation or the read after it could not be ended.
fn refused_commit(shell: &mut GitShell, snapshot: &RepositorySnapshot, command: &'static str) -> Result<(), String> {
    shell.run(command, &[]);
    shell.end_next_operation(unknown_author(), snapshot)
}

/// Returns the open question, with a null number when there is none.
fn question(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Gives the open question `given` as its answer.
fn answer(shell: &mut GitShell, given: &str) -> CommandOutcome {
    let number = question(shell).get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", given)])
}

/// Covers GITBASE-034 and GITBASE-043: a commit refused for want of an author opens the dialog, with all repositories chosen, and the bar keeps the reason.
#[test]
fn commit_when_git_does_not_know_the_author_should_show_the_dialog_with_all_repositories_chosen() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    let before = identity(&shell);

    // Act
    let ended = refused_commit(&mut shell, &snapshot, "git.commit-all");

    // Assert
    assert_eq!(ended, Ok(()));
    assert_eq!(before, Value::Null);
    assert_eq!(identity(&shell), json!({ "name": "", "email": "", "scope": "all", "isSaveEnabled": false }));
    assert_eq!(field(&shell.repository(), "/message/kind"), Some(json!("warning")));
    let text = bar_text(&shell);
    assert!(text.contains("name") && text.contains("mail"), "{text}");
    assert_eq!(shell.commit_message(), "the message");
}

/// Covers GITBASE-043, GITBASE-080 and GITBASE-096: the commands of the dialog fill it, refuse while it is closed, and Cancel closes it again.
#[test]
fn open_identity_dialog_when_called_should_let_commands_fill_it_and_cancel_should_close_it() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let closed: [(&str, Vec<(&str, &str)>); 5] = [
        (SET_NAME, vec![("name", "Ada Example")]),
        (SET_EMAIL, vec![("email", "ada@example.invalid")]),
        (SET_SCOPE, vec![("scope", "repository")]),
        (CONFIRM, Vec::new()),
        (CANCEL, Vec::new()),
    ];

    // Act
    let refused: Vec<String> = closed.iter().map(|(command, arguments)| refusal(&shell.run(command, arguments))).collect();
    let opened = shell.run(OPEN, &[]);
    let empty = identity(&shell);
    shell.run(SET_NAME, &[("name", " Ada Example ")]);
    let half = identity(&shell);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
    let full = identity(&shell);
    let scopes = ["repository", "all"].map(|scope| {
        let outcome = shell.run(SET_SCOPE, &[("scope", scope)]);
        (outcome, identity(&shell).get("scope").cloned())
    });
    let wrong = shell.run(SET_SCOPE, &[("scope", "elsewhere")]);
    let kept = identity(&shell).get("scope").cloned();
    let again = shell.run(OPEN, &[]);
    let cancelled = shell.run(CANCEL, &[]);

    // Assert
    assert_eq!(refused.iter().filter(|reason| reason.is_empty()).count(), 0, "{refused:?}");
    assert_eq!((opened, empty), (CommandOutcome::Completed, json!({ "name": "", "email": "", "scope": "all", "isSaveEnabled": false })));
    assert!(half.get("isSaveEnabled") == Some(&json!(false)), "{half}");
    assert!(full.get("isSaveEnabled") == Some(&json!(true)), "{full}");
    assert_eq!(scopes, [(CommandOutcome::Completed, Some(json!("repository"))), (CommandOutcome::Completed, Some(json!("all")))]);
    assert_ne!(refusal(&wrong), "");
    assert_eq!(kept, Some(json!("all")));
    assert_eq!(again, CommandOutcome::Completed);
    assert_eq!(cancelled, CommandOutcome::Completed);
    assert_eq!(identity(&shell), Value::Null);
    assert_eq!(field(&shell.repository(), "/operations"), Some(json!([])), "opening and cancelling start no operation");
    assert!(shell.next_operation().is_none());
}

/// Covers GITBASE-043 and GITBASE-096: Save and Commit does nothing while a field is empty or not one line, and keeps the dialog open.
#[test]
fn confirm_identity_when_a_field_cannot_be_used_should_refuse_and_keep_the_dialog_open() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    shell.run(OPEN, &[]);
    let cases = [
        ("", "ada@example.invalid"),
        ("   ", "ada@example.invalid"),
        ("Ada Example", ""),
        ("Ada Example", " \t "),
        ("Ada\nExample", "ada@example.invalid"),
        ("Ada Example", "ada@example.invalid\n"),
        ("Ada\0Example", "ada@example.invalid"),
    ];

    for (name, email) in cases {
        shell.run(SET_NAME, &[("name", name)]);
        shell.run(SET_EMAIL, &[("email", email)]);

        // Act
        let outcome = shell.run(CONFIRM, &[]);

        // Assert
        assert_ne!(refusal(&outcome), "", "case: {name:?} {email:?}");
        assert_eq!(identity(&shell).get("isSaveEnabled"), Some(&json!(false)), "case: {name:?} {email:?}");
        assert!(identity(&shell).is_object(), "case: {name:?} {email:?}: the dialog stays open");
        assert!(shell.next_operation().is_none(), "case: {name:?} {email:?}");
    }
    shell.run(SET_NAME, &[("name", "  Ada Example  ")]);
    shell.run(SET_EMAIL, &[("email", "  ada@example.invalid ")]);
    let accepted = shell.run(CONFIRM, &[]);
    let operation = shell.next_operation().expect("the identity is written");
    assert!(number(&accepted).is_some(), "{accepted:?}");
    let expected = GitOperation::SetIdentity { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned(), scope: IdentityScope::AllRepositories };
    assert_eq!(*operation.operation(), expected);
}

/// Covers GITBASE-043, GITCHANGES-034 and GITCHANGES-037: Save and Commit writes Git's configuration at the chosen scope, then retries the commit that was
/// refused.
#[test]
fn confirm_identity_when_a_commit_was_refused_should_write_the_identity_and_commit_again() {
    // Arrange
    let cases = [
        ("git.commit-all", modified(), CommitScope::AllChanges, "all", IdentityScope::AllRepositories),
        ("git.commit-staged", staged(), CommitScope::Staged, "repository", IdentityScope::ThisRepository),
    ];

    for (command, file, scope, scope_name, expected_scope) in cases {
        let snapshot = snapshot_of(vec![file]);
        let clean = snapshot_of(Vec::new());
        let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
        refused_commit(&mut shell, &snapshot, command).expect("the commit fails");
        shell.run(SET_NAME, &[("name", "Ada Example")]);
        shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
        shell.run(SET_SCOPE, &[("scope", scope_name)]);

        // Act
        let confirmed = shell.run(CONFIRM, &[]);

        // Assert
        let identity_operation = shell.next_operation().expect("the identity is written");
        let expected_identity = GitOperation::SetIdentity { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned(), scope: expected_scope };
        assert!(number(&confirmed).is_some(), "case: {command}: {confirmed:?}");
        assert_eq!(*identity_operation.operation(), expected_identity, "case: {command}");
        assert_eq!(field(&shell.repository(), "/operations/1/number"), Some(json!(number(&confirmed))), "case: {command}");
        assert_eq!(identity(&shell), Value::Null, "case: {command}");
        assert!(identity_operation.end(DONE), "case: {command}");
        shell.answer_reads(&snapshot);
        let commit = shell.next_operation().expect("the commit is tried again");
        assert_eq!(*commit.operation(), GitOperation::Commit { message: "the message".to_owned(), scope }, "case: {command}");
        assert!(commit.end(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }), "case: {command}");
        shell.answer_reads(&clean);
        assert_eq!(bar_text(&shell), "Commit 1a2b3c4d was created.", "case: {command}");
        assert_eq!(shell.commit_message(), "", "case: {command}");
        let results = ["/operations/0/result", "/operations/1/result", "/operations/2/result"].map(|pointer| field(&shell.repository(), pointer));
        assert_eq!(results, [Some(json!("failed")), Some(json!("succeeded")), Some(json!("succeeded"))], "case: {command}");
    }
}

/// Covers GITBASE-043 and GITCHANGES-037: the retry commits the message that was attempted, and a message typed meanwhile stays in its box.
#[test]
#[expect(clippy::too_many_lines, reason = "the test checks the attempted message and the box that changed meanwhile together")]
fn confirm_identity_when_the_message_changed_meanwhile_should_commit_the_attempted_one_and_keep_the_new_one() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let clean = snapshot_of(Vec::new());
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    refused_commit(&mut shell, &snapshot, "git.commit-all").expect("the commit fails");
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
    shell.run("git.set-commit-message", &[("text", "a newer message")]);

    // Act
    shell.run(CONFIRM, &[]);
    let identity_operation = shell.next_operation().expect("the identity is written");
    assert!(identity_operation.end(DONE));
    shell.answer_reads(&snapshot);
    let commit = shell.next_operation().expect("the commit is tried again");
    let committed = match commit.operation() {
        GitOperation::Commit { message, .. } => message.clone(),
        other @ (GitOperation::Stage { .. }
        | GitOperation::Unstage { .. }
        | GitOperation::StagePart { .. }
        | GitOperation::UnstagePart { .. }
        | GitOperation::SetIdentity { .. }
        | GitOperation::UndoChanges { .. }
        | GitOperation::Ignore { .. }
        | GitOperation::DeleteFile { .. }
        | GitOperation::Amend { .. }
        | GitOperation::Stash { .. }
        | GitOperation::ApplyStash { .. }
        | GitOperation::PopStash { .. }
        | GitOperation::DropStash { .. }
        | GitOperation::DropAllStashes
        | GitOperation::RestoreStash { .. }
        | GitOperation::Merge { .. }
        | GitOperation::Rebase { .. }
        | GitOperation::SwitchWithStash { .. }
        | GitOperation::CheckoutRemoteWithStash { .. }
        | GitOperation::CheckoutBranch { .. }
        | GitOperation::CheckoutRemoteBranch { .. }
        | GitOperation::CreateBranch { .. }
        | GitOperation::RenameBranch { .. }
        | GitOperation::DeleteBranch { .. }
        | GitOperation::RestoreBranch { .. }
        | GitOperation::Fetch { .. }
        | GitOperation::Pull { .. }
        | GitOperation::Push { .. }
        | GitOperation::PushTags { .. }
        | GitOperation::ForcePush { .. }
        | GitOperation::Sync { .. }
        | GitOperation::CommitAndPush { .. }
        | GitOperation::CommitAndSync { .. }
        | GitOperation::AbortOperation { .. }
        | GitOperation::ContinueOperation { .. }
        | GitOperation::SkipCommit { .. }
        | GitOperation::ResolveConflict { .. }
            | GitOperation::AcceptMerge { .. }
        | GitOperation::AddRemote { .. }
        | GitOperation::EditRemote { .. }
        | GitOperation::RemoveRemote { .. }
        | GitOperation::DeleteRemoteBranch { .. }
        | GitOperation::CheckoutCommit { .. }
        | GitOperation::RevertCommit { .. }
        | GitOperation::ResetBranch { .. }
        | GitOperation::CherryPickCommit { .. }
        | GitOperation::SquashCommits { .. }
        | GitOperation::NewTag { .. }
        | GitOperation::DeleteTag { .. }
        | GitOperation::PushTag { .. }
        | GitOperation::UnsetUpstream { .. }
        | GitOperation::AmendMessage { .. }
        | GitOperation::UndoBranchChange { .. }) => format!("{other:?}"),
    };
    assert!(commit.end(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }));
    shell.answer_reads(&clean);

    // Assert
    assert_eq!(committed, "the message");
    assert_eq!(shell.commit_message(), "a newer message");
}

/// Covers GITBASE-034, GITBASE-035 and GITBASE-043: when Git cannot store the identity, the bar says so and the commit is not tried again.
#[test]
fn confirm_identity_when_git_cannot_store_it_should_show_the_failure_and_not_commit() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    refused_commit(&mut shell, &snapshot, "git.commit-all").expect("the commit fails");
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
    let confirmed = shell.run(CONFIRM, &[]);

    // Act
    let failure = OperationOutcome::Failed { reason: FailureReason::Other, message: GitMessage::from_output(b"error: could not lock config file") };
    let ended = shell.end_next_operation(failure, &snapshot);

    // Assert
    let text = bar_text(&shell);
    assert!(number(&confirmed).is_some(), "{confirmed:?}");
    assert_eq!(ended, Ok(()));
    assert!(text.contains("Could not set the name and e-mail address") && text.contains("could not lock config file"), "{text}");
    assert_eq!(field(&shell.repository(), "/message/kind"), Some(json!("warning")));
    assert_eq!(field(&shell.repository(), "/operations/1/result"), Some(json!("failed")));
    assert_eq!(identity(&shell), Value::Null);
    assert_eq!(shell.commit_message(), "the message");
    assert!(shell.next_operation().is_none(), "the commit is not tried again");
}

/// Covers GITBASE-043 and GITBASE-034: Cancel closes the dialog, writes nothing and leaves the bar and the message as they were.
#[test]
fn cancel_identity_when_the_dialog_is_open_should_close_it_and_leave_the_message_bar_as_it_was() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    refused_commit(&mut shell, &snapshot, "git.commit-all").expect("the commit fails");
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
    let before = (field(&shell.repository(), "/message"), shell.commit_message(), field(&shell.repository(), "/operations"));

    // Act
    let outcome = shell.run(CANCEL, &[]);

    // Assert
    let after = (field(&shell.repository(), "/message"), shell.commit_message(), field(&shell.repository(), "/operations"));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(identity(&shell), Value::Null);
    assert_eq!(after, before);
    assert!(bar_text(&shell).contains("name"), "the failure stays in the bar");
    assert!(shell.next_operation().is_none());
}

/// Covers GITBASE-043 and GITBASE-050: the retried commit asks about unsaved documents as any commit does.
#[test]
fn confirm_identity_when_documents_have_unsaved_changes_should_ask_before_retrying_the_commit() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let clean = snapshot_of(Vec::new());
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    shell.add_editor();
    let path = work_path("a.txt");
    let document = shell.open_document(&path);
    document.update(&mut shell.context, |view, context| view.set_dirty(true, context));
    shell.context.run_until_parked();
    shell.run("git.commit-all", &[]);
    let skipped = answer(&mut shell, "dont-save");
    assert!(!matches!(skipped, CommandOutcome::Failed { .. }), "{skipped:?}");
    refused_commit(&mut shell, &snapshot, "git.commit-all").expect("the commit fails");
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);

    // Act
    shell.run(CONFIRM, &[]);
    let identity_operation = shell.next_operation().expect("the identity is written");
    assert!(identity_operation.end(DONE));
    shell.answer_reads(&snapshot);
    let asked_again = question(&shell);

    // Assert
    assert!(shell.next_operation().is_none(), "the commit waits for the answer");
    assert_eq!(asked_again.get("kind"), Some(&json!("git.save-before-commit")));
    assert_eq!(asked_again.pointer("/items/0/path"), Some(&json!(path.to_string_lossy().into_owned())));
    let saved = answer(&mut shell, "save");
    assert!(!matches!(saved, CommandOutcome::Failed { .. }), "{saved:?}");
    let commit = shell.next_operation().expect("the commit is tried again");
    assert_eq!(*commit.operation(), GitOperation::Commit { message: "the message".to_owned(), scope: CommitScope::AllChanges });
    assert!(commit.end(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }));
    shell.answer_reads(&clean);
}

/// Covers GITBASE-043, GITBASE-087 and ADR 0006: an agent fills the dialog without a permission, and Save and Commit needs Commit, which only the user can turn
/// on.
#[test]
fn confirm_identity_when_an_agent_runs_it_should_need_the_commit_permission() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    refused_commit(&mut shell, &snapshot, "git.commit-all").expect("the commit fails");
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);

    // Act
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            CommandDispatcher::run(CommandId::new(CONFIRM), &CommandArguments::default(), agent_app)
        })
    });

    // Assert
    assert!(refusal(&outcome).contains("Commit"), "{outcome:?}");
    assert!(shell.next_operation().is_none(), "nothing is written");
    assert_eq!(identity(&shell).get("name"), Some(&json!("Ada Example")), "the dialog stays open with what the agent typed");
    assert_eq!(identity(&shell).get("email"), Some(&json!("ada@example.invalid")));
}

/// Covers GITBASE-043, GITBASE-080 and GITBASE-096: the commands of the dialog and what agents need for them.
#[test]
fn create_when_called_should_register_the_identity_dialog_commands_and_their_permissions() {
    // Arrange
    let shell = GitShell::new().expect("the service can be created");
    let needs_commit = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]);
    let cases: [(&str, AgentAccess, &[&str]); 6] = [
        (OPEN, AgentAccess::Harmless, &[]),
        (SET_NAME, AgentAccess::Harmless, &["name"]),
        (SET_EMAIL, AgentAccess::Harmless, &["email"]),
        (SET_SCOPE, AgentAccess::Harmless, &["scope"]),
        (CONFIRM, needs_commit, &[]),
        (CANCEL, AgentAccess::Harmless, &[]),
    ];

    // Act
    let commands: Vec<Command> = cases
        .iter()
        .map(|(id, _, _)| shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).expect("the command is registered"))
        .collect();

    // Assert
    for (command, (id, access, parameters)) in commands.iter().zip(cases) {
        let names: Vec<&str> = command.parameters.iter().map(|parameter| parameter.name).collect();
        assert_eq!((command.id.as_str(), command.agent_access), (id, access), "case: {id}");
        assert_eq!(names, parameters, "case: {id}");
    }
    let set_identity = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new("git.set-identity"))).expect("the command is registered");
    let scope = set_identity.parameters.iter().find(|parameter| parameter.name == "scope");
    assert_eq!(scope.map(|parameter| parameter.is_required), Some(false));
    assert_eq!(set_identity.agent_access, needs_commit);
}

/// Covers GITBASE-043 and GITBASE-096: git.set-identity writes at the scope its argument names, and for all repositories when it is left out.
#[test]
fn set_identity_when_scope_is_given_should_hand_it_to_git() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let cases = [
        (None, IdentityScope::AllRepositories),
        (Some("all"), IdentityScope::AllRepositories),
        (Some("repository"), IdentityScope::ThisRepository),
        (Some(" repository "), IdentityScope::ThisRepository),
    ];

    for (scope, expected) in cases {
        let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
        let mut arguments = vec![("name", "Ada Example"), ("email", "ada@example.invalid")];
        if let Some(scope) = scope {
            arguments.push(("scope", scope));
        }

        // Act
        let outcome = shell.run("git.set-identity", &arguments);

        // Assert
        let operation = shell.next_operation().expect("the operation runs");
        assert!(number(&outcome).is_some(), "case: {scope:?}: {outcome:?}");
        let expected = GitOperation::SetIdentity { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned(), scope: expected };
        assert_eq!(*operation.operation(), expected, "case: {scope:?}");
    }
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    for scope in ["", "local", "global", "everywhere"] {
        let refused = shell.run("git.set-identity", &[("name", "Ada Example"), ("email", "ada@example.invalid"), ("scope", scope)]);
        assert_ne!(refusal(&refused), "", "case: {scope:?}");
        assert!(shell.next_operation().is_none(), "case: {scope:?}");
    }
}

/// Covers GITBASE-043, GITBASE-044 and GITBASE-096: with Git installed, the dialog writes Git's own configuration at either scope and the commit then makes the
/// author.
#[test]
fn commit_when_git_does_not_know_the_author_should_save_the_identity_and_commit() {
    // Arrange
    for (scope, is_local) in [("all", false), ("repository", true)] {
        let repository = TestRepository::new().expect("git works");
        repository.commit_file("a.txt", "first\n").expect("git works");
        fs::write(repository.user_configuration(), "[user]\n\tuseConfigOnly = true\n").expect("the folder is writable");
        repository.write("a.txt", "second\n").expect("the folder is writable");
        let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
        shell.open_solution(&repository.folder());
        shell.finish_reading();
        shell.run("git.set-commit-message", &[("text", "from the dialog")]);

        // Act
        shell.run("git.commit-all", &[]);
        shell.finish_reading();
        let opened = identity(&shell);
        shell.run(SET_NAME, &[("name", "Grace Example")]);
        shell.run(SET_EMAIL, &[("email", "grace@example.invalid")]);
        shell.run(SET_SCOPE, &[("scope", scope)]);
        let confirmed = shell.run(CONFIRM, &[]);
        shell.finish_reading();

        // Assert
        let local = repository.git(["config", "--local", "--get", "user.name"]).ok();
        let global = fs::read_to_string(repository.user_configuration()).expect("the configuration is there");
        let log = repository.git(["log", "--format=%an <%ae>", "-1"]).ok();
        assert!(number(&confirmed).is_some(), "case: {scope}: {confirmed:?}");
        assert_eq!(opened, json!({ "name": "", "email": "", "scope": "all", "isSaveEnabled": false }), "case: {scope}");
        assert_eq!(local.as_deref(), is_local.then_some("Grace Example"), "case: {scope}");
        assert_eq!(global.contains("Grace Example"), !is_local, "case: {scope}: {global}");
        assert_eq!(log.as_deref(), Some("Grace Example <grace@example.invalid>"), "case: {scope}");
        assert_eq!(identity(&shell), Value::Null, "case: {scope}");
        assert!(bar_text(&shell).starts_with("Commit "), "case: {scope}: {}", bar_text(&shell));
    }
}

/// Returns the main window with `snapshot` read and `message` in the message box.
///
/// # Errors
///
/// Returns why the repository or the main window could not be set up.
fn window_with(snapshot: &RepositorySnapshot, message: &str) -> Result<GitWindow, String> {
    let shell = shell_with(snapshot, message)?;
    GitWindow::new(shell)
}

/// Ends the commit that `git` started because Git does not know the author, so that the dialog opens.
///
/// # Errors
///
/// Returns why the operation or the read after it could not be ended.
fn fail_commit(git: &mut GitWindow, snapshot: &RepositorySnapshot) -> Result<(), String> {
    git.shell.run("git.commit-all", &[]);
    git.shell.end_next_operation(unknown_author(), snapshot)?;
    git.window.run_until_parked();
    git.shell.context.run_until_parked();
    Ok(())
}

/// Returns the window of the dialog beside the main window `git`, once it has drawn.
fn dialog_window(git: &mut GitWindow) -> Option<VisualTestContext> {
    let main = git.window.update(|window, _| window.window_handle());
    let handle = git.shell.context.windows().into_iter().find(|handle| *handle != main)?;
    let dialog = VisualTestContext::from_window(handle, &git.shell.context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Clicks the middle of the element `selector` of `window`. A missing element is clicked nowhere, and the test then misses what the click does.
fn click(window: &mut VisualTestContext, selector: &'static str) {
    if let Some(bounds) = window.debug_bounds(selector) {
        window.simulate_click(bounds.center(), Modifiers::none());
    }
    window.run_until_parked();
}

/// Returns how many windows the workbench has.
fn window_count(git: &GitWindow) -> usize {
    git.shell.context.windows().len()
}

/// Covers GITBASE-043 and THEMEDARK-185: the dialog opens in a window of its own with the two fields, the two choices with the first chosen, and the two
/// buttons.
#[test]
fn dialog_window_when_a_commit_fails_for_want_of_an_author_should_show_its_fields_choices_and_buttons() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    let before = (dialog_window(&mut git).is_some(), window_count(&git));
    fail_commit(&mut git, &snapshot).expect("the commit fails");

    // Act
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    let title = dialog.window_title();
    let frame = dialog.update(|window, _| window.viewport_size());
    let selectors = [
        "identity-name-label",
        "identity-email-label",
        "identity-name-box",
        "identity-email-box",
        "identity-scope-all",
        "identity-scope-repository",
        "dialog-button-Save and Commit",
        "dialog-button-Cancel",
    ];
    let parts: [Bounds<Pixels>; 8] = selectors.map(|selector| dialog.debug_bounds(selector).expect("the dialog draws its parts"));
    let dots = ["identity-scope-all-radio-dot", "identity-scope-repository-radio-dot"].map(|selector| dialog.debug_bounds(selector).is_some());

    // Assert
    let [name_label, email_label, name_box, email_box, all, repository, save, cancel] = parts;
    assert_eq!(before, (false, 1));
    assert_eq!(title.as_deref(), Some("Set Name and E-mail Address"));
    assert_eq!(dots, [true, false], "For all repositories is chosen at first");
    assert!(name_label.bottom() <= name_box.top() && name_box.bottom() < email_label.top() && email_label.bottom() <= email_box.top());
    assert!(email_box.bottom() < all.top() && all.bottom() <= repository.top() && repository.bottom() < save.top());
    assert!(save.right() < cancel.left() && name_box.left() >= px(0.0) && cancel.right() <= frame.width && save.bottom() <= frame.height);
    assert_eq!(identity(&git.shell), json!({ "name": "", "email": "", "scope": "all", "isSaveEnabled": false }));
}

/// Covers GITBASE-043 and QUESTION-025: clicking a choice chooses it, and its round button moves.
#[test]
fn dialog_window_when_a_choice_is_clicked_should_choose_it() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    let before = ["identity-scope-all-radio-dot", "identity-scope-repository-radio-dot"].map(|selector| dialog.debug_bounds(selector).is_some());

    // Act
    click(&mut dialog, "identity-scope-repository");

    // Assert
    let after = ["identity-scope-all-radio-dot", "identity-scope-repository-radio-dot"].map(|selector| dialog.debug_bounds(selector).is_some());
    assert_eq!(before, [true, false]);
    assert_eq!(after, [false, true]);
    assert_eq!(identity(&git.shell).get("scope"), Some(&json!("repository")));
}

/// Covers GITBASE-043 and QUESTION-026: an Enter that was down before the dialog opened does not save and commit.
#[test]
fn dialog_window_when_enter_was_already_down_should_not_save_or_commit() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    dialog.simulate_input("Ada Example");
    dialog.simulate_keystrokes("tab");
    dialog.simulate_input("ada@example.invalid");
    let keystroke = Keystroke { key: "enter".to_owned(), ..Keystroke::default() };

    // Act
    dialog.simulate_event(KeyDownEvent { keystroke, is_held: true, prefer_character_input: false });
    git.shell.context.run_until_parked();

    // Assert
    assert!(identity(&git.shell).is_object(), "the dialog stays open");
    assert_eq!(window_count(&git), 2);
    assert!(git.shell.next_operation().is_none());
}

/// Covers GITBASE-043, QUESTION-002 and QUESTION-025: typing fills the fields, Tab goes around the controls, Space chooses the scope, and Enter saves and
/// commits.
#[test]
fn dialog_window_when_its_keys_are_used_should_fill_the_fields_choose_the_scope_and_save() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let clean = snapshot_of(Vec::new());
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");

    // Act
    dialog.simulate_input("Ada Example");
    dialog.simulate_keystrokes("tab");
    dialog.simulate_input("ada@example.invalid");
    dialog.simulate_keystrokes("tab tab");
    dialog.simulate_keystrokes("space");
    let chosen = identity(&git.shell).get("scope").cloned();
    dialog.simulate_keystrokes("tab");
    dialog.simulate_keystrokes("enter");
    git.shell.context.run_until_parked();
    let identity_operation = git.shell.next_operation().expect("the identity is written");
    let saved = identity_operation.operation().clone();
    assert!(identity_operation.end(DONE));
    git.shell.answer_reads(&snapshot);
    let commit = git.shell.next_operation().expect("the commit is tried again");
    let committed = commit.operation().clone();
    assert!(commit.end(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }));
    git.shell.answer_reads(&clean);
    git.window.run_until_parked();

    // Assert
    assert_eq!(chosen, Some(json!("repository")));
    assert_eq!(
        saved,
        GitOperation::SetIdentity { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned(), scope: IdentityScope::ThisRepository }
    );
    assert_eq!(committed, GitOperation::Commit { message: "the message".to_owned(), scope: CommitScope::AllChanges });
    assert_eq!(window_count(&git), 1, "the dialog closed");
    assert_eq!(identity(&git.shell), Value::Null);
    assert_eq!(bar_text(&git.shell), "Commit 1a2b3c4d was created.");
}

/// Covers GITBASE-043: Save and Commit does nothing while a field is empty, whether clicked or pressed with Enter.
#[test]
fn dialog_window_when_a_field_is_empty_should_keep_the_dialog_open_on_save_and_enter() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    dialog.simulate_input("Ada Example");

    // Act
    click(&mut dialog, "dialog-button-Save and Commit");
    dialog.simulate_keystrokes("enter");
    git.shell.context.run_until_parked();

    // Assert
    assert_eq!(identity(&git.shell).get("name"), Some(&json!("Ada Example")));
    assert_eq!(identity(&git.shell).get("email"), Some(&json!("")));
    assert_eq!(identity(&git.shell).get("isSaveEnabled"), Some(&json!(false)));
    assert_eq!(window_count(&git), 2);
    assert!(git.shell.next_operation().is_none());
}

/// Covers GITBASE-043: Cancel, Esc and the close button close the dialog, write nothing and leave the bar and the message as they were.
#[test]
fn dialog_window_when_cancelled_or_closed_should_change_nothing() {
    // Arrange
    type Press = fn(&mut VisualTestContext);
    let cases: [(&str, Press); 4] = [
        ("Cancel", |dialog| click(dialog, "dialog-button-Cancel")),
        ("Escape", |dialog| dialog.simulate_keystrokes("escape")),
        ("the close button", |dialog| click(dialog, "dialog-close")),
        ("the window's close", |dialog| {
            dialog.simulate_close();
        }),
    ];

    for (case, press) in cases {
        let snapshot = snapshot_of(vec![modified()]);
        let mut git = window_with(&snapshot, "the message").expect("the main window opens");
        fail_commit(&mut git, &snapshot).expect("the commit fails");
        let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
        dialog.simulate_input("Ada Example");
        let before = (bar_text(&git.shell), git.shell.commit_message(), field(&git.shell.repository(), "/operations"));

        // Act
        press(&mut dialog);
        git.shell.context.run_until_parked();
        git.window.run_until_parked();

        // Assert
        assert_eq!(identity(&git.shell), Value::Null, "case: {case}");
        assert_eq!(window_count(&git), 1, "case: {case}");
        let after = (bar_text(&git.shell), git.shell.commit_message(), field(&git.shell.repository(), "/operations"));
        assert_eq!(after, before, "case: {case}");
        assert!(git.shell.next_operation().is_none(), "case: {case}");
    }
}

/// Covers GITBASE-004, GITBASE-043 and GITBASE-080: without a solution there is nothing for the dialog to change, so it does not open.
#[test]
fn open_identity_dialog_when_no_solution_is_open_should_refuse() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");

    // Act
    let outcome = shell.run(OPEN, &[]);

    // Assert
    assert!(!refusal(&outcome).is_empty(), "{outcome:?}");
    assert_eq!(identity(&shell), Value::Null);
    assert!(shell.next_operation().is_none());
}

/// Covers GITBASE-043 and GITBASE-015: closing the solution closes the dialog and starts nothing.
#[test]
fn close_solution_when_the_identity_dialog_is_open_should_close_it_and_start_nothing() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let _dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    git.shell.run(SET_NAME, &[("name", "Ada Example")]);
    git.shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);

    // Act
    git.shell.close_solution();
    git.window.run_until_parked();

    // Assert
    assert_eq!(identity(&git.shell), Value::Null);
    assert_eq!(window_count(&git), 1);
    assert!(git.shell.next_operation().is_none());
}

/// Covers GITBASE-001 and GITBASE-043: a dialog opened without a refused commit saves the identity and commits what the Commit button would.
#[test]
fn confirm_identity_when_no_commit_was_refused_should_commit_as_the_button_does() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let clean = snapshot_of(Vec::new());
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");

    // Act
    let opened = shell.run(OPEN, &[]);
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
    let confirmed = shell.run(CONFIRM, &[]);

    // Assert
    let identity_operation = shell.next_operation().expect("the identity is written");
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(number(&confirmed).is_some(), "{confirmed:?}");
    assert!(identity_operation.end(DONE));
    shell.answer_reads(&snapshot);
    let commit = shell.next_operation().expect("the commit starts");
    assert_eq!(*commit.operation(), GitOperation::Commit { message: "the message".to_owned(), scope: CommitScope::AllChanges });
    assert!(commit.end(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }));
    shell.answer_reads(&clean);
    assert_eq!(shell.commit_message(), "");
    assert_eq!(bar_text(&shell), "Commit 1a2b3c4d was created.");
}

/// Covers GITBASE-043 and GITBASE-035: without a commit message the dialog stays open and says what is missing before anything is written.
#[test]
fn confirm_identity_when_opened_by_command_and_the_message_is_empty_should_ask_for_one() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.run(OPEN, &[]);
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);

    // Act
    let outcome = shell.run(CONFIRM, &[]);

    // Assert
    assert_eq!(refusal(&outcome), "Type a message for the commit first.");
    assert_eq!(bar_text(&shell), "Type a message for the commit first.");
    assert!(identity(&shell).is_object(), "the dialog stays open");
    assert_eq!(field(&shell.repository(), "/operations"), Some(json!([])));
    assert!(shell.next_operation().is_none());
}

/// Covers GITBASE-043: with an empty message nothing is written, also when the Commit button itself has nothing to commit.
#[test]
fn confirm_identity_when_opened_by_command_and_nothing_can_be_committed_with_an_empty_message_should_ask_for_one() {
    // Arrange
    let snapshot = snapshot_of(Vec::new());
    let mut shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    shell.run(OPEN, &[]);
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);

    // Act
    let outcome = shell.run(CONFIRM, &[]);

    // Assert
    assert_eq!(refusal(&outcome), "Type a message for the commit first.");
    assert_eq!(bar_text(&shell), "Type a message for the commit first.");
    assert!(identity(&shell).is_object(), "the dialog stays open");
    assert_eq!(field(&shell.repository(), "/operations"), Some(json!([])));
    assert!(shell.next_operation().is_none());
}

/// Covers GITBASE-043 and QUESTION-025: Left and Right move the focus from button to button and wrap around, and Enter then presses the focused one.
#[test]
fn dialog_window_arrow_keys_when_pressed_should_move_between_the_buttons_and_wrap() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    dialog.simulate_input("Ada Example");
    dialog.simulate_keystrokes("tab");
    dialog.simulate_input("ada@example.invalid");
    dialog.simulate_keystrokes("tab tab tab");

    // Act
    dialog.simulate_keystrokes("left right enter");
    git.shell.context.run_until_parked();

    // Assert
    let saved = git.shell.next_operation().expect("Save and Commit starts").operation().clone();
    let expected = GitOperation::SetIdentity { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned(), scope: IdentityScope::AllRepositories };
    assert_eq!(saved, expected);
}

/// Covers GITBASE-043, GITBASE-015 and GITBASE-080: opening another solution closes the dialog and starts nothing.
#[test]
fn open_solution_when_the_identity_dialog_is_open_should_close_it_and_start_nothing() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let _dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    git.shell.run(SET_NAME, &[("name", "Ada Example")]);
    git.shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
    let other = RepositorySnapshot { top_folder: work_folder().join("Other"), ..snapshot.clone() };

    // Act
    git.shell.open_solution(&other.top_folder);
    git.shell.answer_next(RepositoryReading::Ready(Box::new(other))).expect("the other repository is read");
    git.window.run_until_parked();

    // Assert
    assert_eq!(identity(&git.shell), Value::Null);
    assert_eq!(window_count(&git), 1);
    assert!(git.shell.next_operation().is_none());
}

/// Covers GITBASE-043 and GITCHANGES-037: when Git still does not know the author after the identity was saved, the dialog opens again and a second
/// Save and Commit writes the identity and tries the commit once more.
#[test]
fn commit_when_git_still_does_not_know_the_author_should_open_the_dialog_again_and_retry_the_commit() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    refused_commit(&mut shell, &snapshot, "git.commit-all").expect("the commit fails");
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
    shell.run(CONFIRM, &[]);
    let first_write = shell.next_operation().expect("the identity is written");
    assert!(first_write.end(DONE));
    shell.answer_reads(&snapshot);
    let first_retry = shell.next_operation().expect("the commit is tried again");
    assert!(first_retry.end(unknown_author()));
    shell.answer_reads(&snapshot);

    // Act
    let reopened = identity(&shell);
    shell.run(SET_NAME, &[("name", "Grace Example")]);
    shell.run(SET_EMAIL, &[("email", "grace@example.invalid")]);
    let second = shell.run(CONFIRM, &[]);
    let second_write = shell.next_operation().expect("the identity is written again");
    assert!(second_write.end(DONE));
    shell.answer_reads(&snapshot);
    let second_retry = shell.next_operation().expect("the commit is tried once more");

    // Assert
    assert!(reopened.is_object(), "the dialog is open again: {reopened}");
    assert_eq!(reopened.get("scope"), Some(&json!("all")));
    assert!(number(&second).is_some(), "{second:?}");
    assert_eq!(*second_retry.operation(), GitOperation::Commit { message: "the message".to_owned(), scope: CommitScope::AllChanges });
}

/// Covers GITBASE-043 and GITBASE-015: when another solution is opened while the identity is being written, the refused commit is not tried again in it.
#[test]
fn confirm_identity_when_another_solution_is_opened_meanwhile_should_not_commit_in_it() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
    refused_commit(&mut shell, &snapshot, "git.commit-all").expect("the commit fails");
    shell.run(SET_NAME, &[("name", "Ada Example")]);
    shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
    let confirmed = shell.run(CONFIRM, &[]);
    let write = shell.next_operation().expect("the identity is written");
    let other = RepositorySnapshot { top_folder: work_folder().join("Other"), ..snapshot.clone() };

    // Act
    shell.open_solution(&other.top_folder);
    shell.answer_next(RepositoryReading::Ready(Box::new(other.clone()))).expect("the other repository is read");
    assert!(write.end(DONE));
    let _answered = shell.answer_reads(&other);

    // Assert
    assert!(number(&confirmed).is_some(), "{confirmed:?}");
    assert!(shell.next_operation().is_none(), "no commit in the repository opened meanwhile");
}

/// Covers GITBASE-064, THEMEDARK-185 and QUESTION-016: the dialog is drawn with the theme's dialog colors, its title bar included.
#[test]
fn dialog_window_when_shown_should_draw_its_parts_with_the_colors_of_dialogs() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    let theme = Theme::dark();

    // Act
    let painted: Vec<_> = dialog.update(|window, _| window.painted_quads().into_iter().filter_map(|quad| quad.background.as_solid()).collect());

    // Assert
    for (part, color) in
        [("title bar", theme.colors.dialog_title_bar_fill), ("body", theme.colors.dialog_fill), ("text boxes", theme.colors.dialog_text_box_fill)]
    {
        assert!(painted.contains(&to_color(color)), "{part} has its theme color");
    }
}

/// Covers GITBASE-043 and QUESTION-035: while the dialog is open, the main window takes no clicks, and does again once the dialog is closed.
#[test]
fn dialog_window_when_open_should_keep_the_main_window_from_taking_clicks() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let shell = shell_with(&snapshot, "the message").expect("the repository is read");
    let mut git =
        GitWindow::with_tool_windows(shell, |app, service, docking| register_git_changes_window(app, service, docking).map_err(|error| error.to_string()))
            .expect("the main window opens");
    git.window.simulate_resize(size(px(1_800.0), px(1_000.0)));
    git.window.run_until_parked();
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");

    // Act
    let clicked_during = git.click("git-commit-button");
    let started_during = git.shell.next_operation().is_some();
    dialog.simulate_keystrokes("escape");
    git.shell.context.run_until_parked();
    git.window.run_until_parked();
    let clicked_after = git.click("git-commit-button");
    let started_after = git.shell.next_operation().is_some();

    // Assert
    assert_eq!((clicked_during, clicked_after), (true, true), "the commit button was there to be clicked");
    assert!(!started_during, "the click did not reach the main window while the dialog was open");
    assert!(started_after, "it works again after the dialog closed");
}

/// Covers GITBASE-043 and QUESTION-025: Space presses the focused button, here Cancel, which closes the dialog without writing anything.
#[test]
fn dialog_window_when_space_is_pressed_on_the_focused_cancel_button_should_close_without_writing() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    dialog.simulate_input("Ada Example");
    dialog.simulate_keystrokes("tab tab tab tab tab");
    let before = (bar_text(&git.shell), git.shell.commit_message(), field(&git.shell.repository(), "/operations"));

    // Act
    dialog.simulate_keystrokes("space");
    git.shell.context.run_until_parked();
    git.window.run_until_parked();

    // Assert
    assert_eq!(identity(&git.shell), Value::Null, "the dialog closed");
    assert_eq!(window_count(&git), 1, "its window closed");
    let after = (bar_text(&git.shell), git.shell.commit_message(), field(&git.shell.repository(), "/operations"));
    assert_eq!(after, before, "nothing was written and the bar and the message stayed");
    assert!(git.shell.next_operation().is_none());
}

/// Covers GITBASE-043 and QUESTION-025: Enter presses the focused button, here Cancel, which closes the dialog without writing anything.
#[test]
fn dialog_window_when_enter_is_pressed_on_the_focused_cancel_button_should_close_without_writing() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    dialog.simulate_input("Ada Example");
    dialog.simulate_keystrokes("tab tab tab tab tab");
    let before = (bar_text(&git.shell), git.shell.commit_message(), field(&git.shell.repository(), "/operations"));

    // Act
    dialog.simulate_keystrokes("enter");
    git.shell.context.run_until_parked();
    git.window.run_until_parked();

    // Assert
    assert_eq!(identity(&git.shell), Value::Null, "the dialog closed");
    assert_eq!(window_count(&git), 1, "its window closed");
    let after = (bar_text(&git.shell), git.shell.commit_message(), field(&git.shell.repository(), "/operations"));
    assert_eq!(after, before, "nothing was written and the bar and the message stayed");
    assert!(git.shell.next_operation().is_none());
}

/// Covers GITBASE-043: opening the dialog while it is open keeps its one window and what was typed into its fields.
#[test]
fn dialog_window_when_the_dialog_is_opened_again_should_keep_its_window_and_fields() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    dialog.simulate_input("Ada Example");
    git.shell.context.run_until_parked();

    // Act
    let outcome = git.shell.run(OPEN, &[]);
    git.window.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(window_count(&git), 2, "the dialog is in one window only");
    assert_eq!(identity(&git.shell).get("name"), Some(&json!("Ada Example")), "what was typed stays");
}

/// Covers GITBASE-043, GITBASE-096 and GITBASE-100: what commands put into the open dialog shows in its fields and choices.
#[test]
fn dialog_window_when_commands_fill_it_should_show_them_in_its_fields_and_choices() {
    // Arrange
    let snapshot = snapshot_of(vec![modified()]);
    let mut git = window_with(&snapshot, "the message").expect("the main window opens");
    fail_commit(&mut git, &snapshot).expect("the commit fails");
    let mut dialog = dialog_window(&mut git).expect("the dialog opens in a window of its own");
    git.shell.run(SET_NAME, &[("name", "Ada Example")]);
    git.shell.run(SET_EMAIL, &[("email", "ada@example.invalid")]);
    git.shell.run(SET_SCOPE, &[("scope", "repository")]);
    git.window.run_until_parked();
    dialog.run_until_parked();

    // Act
    dialog.simulate_input("!");
    git.shell.context.run_until_parked();
    let dots = ["identity-scope-all-radio-dot", "identity-scope-repository-radio-dot"].map(|selector| dialog.debug_bounds(selector).is_some());

    // Assert
    assert_eq!(identity(&git.shell).get("name"), Some(&json!("Ada Example!")), "the typing goes on from what the command put in the field");
    assert_eq!(dots, [false, true], "the choice follows the command");
}

/// Covers GITBASE-004 and GITBASE-043: without a usable repository the dialog does not open, whatever the state says.
#[test]
fn open_identity_dialog_when_there_is_no_usable_repository_should_refuse_in_every_state() {
    // Arrange
    let version = GitVersion::parse("git version 2.10.2").expect("it is a version");
    let cases = [
        ("the solution lies in no repository", RepositoryReading::NoRepository),
        ("Git is not installed", RepositoryReading::GitNotFound),
        ("Git is too old", RepositoryReading::GitTooOld { installed: version, needed: GitVersion::MINIMUM }),
        ("the repository cannot be read", RepositoryReading::Unreadable { message: GitMessage::from_output(b"fatal: no") }),
    ];

    for (case, reading) in cases {
        let mut shell = GitShell::new().expect("the service can be created");
        shell.open_solution(&work_folder());
        shell.answer_next(reading).expect("the repository is read");

        // Act
        let outcome = shell.run(OPEN, &[]);

        // Assert
        assert!(!refusal(&outcome).is_empty(), "case: {case}: {outcome:?}");
        assert_eq!(identity(&shell), Value::Null, "case: {case}");
        assert!(shell.next_operation().is_none(), "case: {case}");
    }
    let mut reading = GitShell::new().expect("the service can be created");
    reading.open_solution(&work_folder());
    let while_reading = reading.run(OPEN, &[]);
    assert!(!refusal(&while_reading).is_empty(), "while the repository is still read: {while_reading:?}");
    assert_eq!(identity(&reading), Value::Null);
}

/// Covers OPTIONS-005 and GITBASE-043: when Git refuses a commit for want of an author, the dialog opens for whoever started the commit, unless that is an
/// agent while the options window is open. The commit has failed either way, and the bar says why.
#[test]
fn commit_when_git_does_not_know_the_author_should_show_no_dialog_of_an_agent_over_the_options_window() {
    let cases = [
        (CommandOrigin::User, false, true),
        (CommandOrigin::User, true, true),
        (CommandOrigin::Agent(None), false, true),
        (CommandOrigin::Agent(None), true, false),
    ];
    for (origin, is_options_open, is_shown) in cases {
        // Arrange
        let snapshot = snapshot_of(vec![modified()]);
        let mut shell = shell_with(&snapshot, "the message").expect("the repository is read");
        let options = if is_options_open { shell.run("tools.options", &[]) } else { CommandOutcome::Completed };

        // Act
        shell.switch_on(&["Commit"]);
        let started = shell.context.update(|app| {
            let permissions: BTreeSet<&'static str> = ["Commit"].into_iter().collect();
            CommandDispatcher::run_with_permissions(app, origin, permissions, |commit_app| {
                CommandDispatcher::run(CommandId::new("git.commit-all"), &CommandArguments::default(), commit_app)
            })
        });
        let ended = shell.end_next_operation(unknown_author(), &snapshot);

        // Assert
        let case = format!("{origin:?}, the options window is open: {is_options_open}");
        assert_eq!(options, CommandOutcome::Completed, "{case}");
        assert!(number(&started).is_some(), "{case}: {started:?}");
        assert_eq!(ended, Ok(()), "{case}");
        assert_eq!(identity(&shell) != Value::Null, is_shown, "{case}: {}", identity(&shell));
        assert_eq!(field(&shell.repository(), "/message/kind"), Some(json!("warning")), "{case}");
    }
}
