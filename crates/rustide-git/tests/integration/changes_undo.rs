//! Behavior tests for undoing changes in the Git Changes window (specs/git/git-changes.md, GITCHANGES-062 to GITCHANGES-064, GITBASE-051,
//! GITBASE-060, GITBASE-061, GITBASE-063, GITBASE-064 and GITBASE-084).

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{ChangeKind, ChangeSection, ChangedFile, GitOperation, RepositoryPath, RepositoryReading};
use rustide_platform::RecycleBin;
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StateRegistry};
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, modified, snapshot_with, staged},
    git_shell::{changed, work_folder, work_path},
};

/// Returns a new file in Changes that Git does not know yet.
fn new_file(path: &str) -> ChangedFile {
    changed(path, ChangeSection::Changes, ChangeKind::Added)
}

/// Returns a deleted file in Changes.
fn deleted_file(path: &str) -> ChangedFile {
    changed(path, ChangeSection::Changes, ChangeKind::Deleted)
}

/// Returns the state of the open question, or an empty value when it is closed.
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
        .filter_map(|answer| answer.get("label")?.as_str().map(str::to_owned))
        .collect()
}

/// Returns the id of the open question as text.
fn question_number(changes: &ChangesWindow) -> String {
    question(changes).get("id").map_or_default(Value::to_string)
}

/// Gives the open question the answer `answer`.
fn answer(changes: &mut ChangesWindow, answer: &str) -> CommandOutcome {
    let number = question_number(changes);
    changes.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns the files that the undo that was started restores and deletes.
fn started_undo(changes: &ChangesWindow) -> Option<(Vec<String>, Vec<String>)> {
    let operation = changes.git.shell.next_operation()?;
    let names = |paths: &[RepositoryPath]| paths.iter().map(RepositoryPath::to_text).collect();
    match operation.operation() {
        GitOperation::UndoChanges { restore, delete } => Some((names(restore), names(delete))),
        GitOperation::Stage { .. }
        | GitOperation::Unstage { .. }
        | GitOperation::StagePart { .. }
        | GitOperation::UnstagePart { .. }
        | GitOperation::Commit { .. }
        | GitOperation::SetIdentity { .. }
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
        | GitOperation::UndoBranchChange { .. } => None,
    }
}

/// Runs `git.undo-changes` on `name`, or on the top folder when `name` is empty.
fn undo(changes: &mut ChangesWindow, _section: &str, name: &str) -> CommandOutcome {
    let path = if name.is_empty() { work_folder() } else { work_path(name) };
    changes.run("git.undo-changes", &[("path", &path.to_string_lossy())])
}

/// Runs a command on behalf of an agent, as `CommandDispatcher::run_for` does.
fn run_as_agent(app: &mut App, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
}

/// Covers GITCHANGES-062, GITBASE-060, GITBASE-061 and GITBASE-064: a modified file is undone only after a question whose default is Cancel and whose
/// buttons name the action, and the question lists the file.
#[test]
fn undo_changes_when_a_file_is_modified_should_ask_first_and_restore_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("src/Cart.cs")]).expect("the window opens");
    let path = work_path("src/Cart.cs").to_string_lossy().into_owned();

    // Act
    let asked = changes.run("git.undo-changes", &[("path", &path)]);
    let question_while_open = question(&changes);
    let labels = answer_labels(&changes);
    let no_operation_while_open = changes.git.shell.next_operation().is_none();
    let canceled = answer(&mut changes, "cancel");
    let after_cancel = changes.git.shell.next_operation().is_none();
    changes.run("git.undo-changes", &[("path", &path)]);
    let answered = answer(&mut changes, "undo");

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "the question opens: {asked:?}");
    assert_eq!(question_while_open.get("kind"), Some(&json!("git.undo-changes")));
    assert_eq!(question_while_open.get("title"), Some(&json!("Undo Changes")));
    assert_eq!(labels, ["Undo Changes", "Cancel"]);
    let answers = question_while_open.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
    let is_cancel_default =
        answers.iter().filter(|answer| answer.get("isDefault") == Some(&json!(true))).all(|answer| answer.get("label") == Some(&json!("Cancel")));
    let is_cancel_way_out =
        answers.iter().filter(|answer| answer.get("isWayOut") == Some(&json!(true))).all(|answer| answer.get("label") == Some(&json!("Cancel")));
    assert!(is_cancel_default && is_cancel_way_out, "Cancel is the default and the way out: {answers:?}");
    assert_eq!(question_while_open.get("itemCount"), Some(&json!(1)));
    assert_eq!(question_while_open.pointer("/items/0/path"), Some(&json!(path.as_str())));
    assert!(question_while_open.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("Cart.cs")), "{question_while_open}");
    assert!(no_operation_while_open && after_cancel, "nothing runs while asked or after Cancel");
    assert!(matches!(canceled, CommandOutcome::Completed), "{canceled:?}");
    assert!(matches!(answered, CommandOutcome::Completed), "{answered:?}");
    assert_eq!(started_undo(&changes), Some((vec!["src/Cart.cs".to_owned()], Vec::new())));
}

/// Covers GITCHANGES-062 and GITBASE-061: on the repository row the undo covers every file of Changes, the question gives their number, how many are new
/// and that new files go to the recycle bin, and the operation restores tracked files and deletes new ones.
#[test]
fn undo_changes_when_the_repository_row_is_undone_should_name_the_number_and_new_files() {
    // Arrange
    let files = vec![modified("a.txt"), new_file("b.txt"), new_file("c.txt"), deleted_file("d.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");

    // Act
    undo(&mut changes, "changes", "");
    let shown = question(&changes);
    let text = format!(
        "{} {} {}",
        shown.get("question").and_then(Value::as_str).unwrap_or_default(),
        shown.get("note").and_then(Value::as_str).unwrap_or_default(),
        shown.get("items").map_or_default(Value::to_string)
    );
    let shown_kind = shown.get("kind").cloned();
    answer(&mut changes, "undo");

    // Assert
    assert_eq!(shown_kind, Some(json!("git.undo-changes")));
    assert_eq!(shown.get("itemCount"), Some(&json!(4)));
    assert!(text.contains('4'), "four files are named: {text}");
    assert!(text.contains('2'), "two new files are named: {text}");
    assert!(text.to_lowercase().contains(&RecycleBin::name().to_lowercase()), "the recycle bin is named: {text}");
    let expected_restore = vec!["a.txt".to_owned(), "d.txt".to_owned()];
    let expected_delete = vec!["b.txt".to_owned(), "c.txt".to_owned()];
    assert_eq!(started_undo(&changes), Some((expected_restore, expected_delete)));
}

/// Covers GITCHANGES-062: the folder row's undo covers all files of Changes below it.
#[test]
fn undo_changes_when_a_folder_is_undone_should_cover_the_files_below_it() {
    // Arrange
    let files = vec![modified("src/a.txt"), modified("src/deep/b.txt"), modified("other.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");

    // Act
    undo(&mut changes, "changes", "src");
    let shown = question(&changes);
    answer(&mut changes, "undo");

    // Assert
    assert_eq!(shown.get("itemCount"), Some(&json!(2)), "{shown}");
    assert_eq!(started_undo(&changes), Some((vec!["src/a.txt".to_owned(), "src/deep/b.txt".to_owned()], Vec::new())));
}

/// Covers GITCHANGES-064: a staged file cannot be undone, since it has to be unstaged first.
#[test]
fn undo_changes_when_the_file_is_only_staged_should_fail_without_a_question() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![staged("src/one.txt")]).expect("the window opens");
    let path = work_path("src/one.txt").to_string_lossy().into_owned();

    // Act
    let outcome = changes.run("git.undo-changes", &[("path", &path)]);

    // Assert
    let message = match outcome {
        CommandOutcome::Failed { message } => message,
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("unexpected outcome: {other:?}"),
    };
    assert!(message.to_lowercase().contains("no changes to undo"), "message: {message}");
    assert_eq!(question(&changes).get("id"), Some(&Value::Null));
    assert!(changes.git.shell.next_operation().is_none());
}

/// Covers GITCHANGES-062 and GITCHANGES-090: without a path the command acts on the selected row of Changes.
#[test]
fn undo_changes_when_no_path_is_given_should_act_on_the_selected_row_of_changes() {
    // Arrange
    let files = vec![staged("staged.txt"), modified("src/one.txt"), modified("src/two.txt")];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let folder = work_path("src").to_string_lossy().into_owned();
    changes.run("git.select-change", &[("section", "changes"), ("path", &folder)]);

    // Act
    changes.run("git.undo-changes", &[]);
    let shown = question(&changes);
    answer(&mut changes, "undo");

    // Assert
    assert_eq!(shown.get("itemCount"), Some(&json!(2)), "{shown}");
    assert_eq!(started_undo(&changes), Some((vec!["src/one.txt".to_owned(), "src/two.txt".to_owned()], Vec::new())));
}

/// Covers GITBASE-051 and GITBASE-084: a document with unsaved changes that the undo could change is asked about first, and its question comes before the
/// undo question. Cancel starts nothing, and going on without saving keeps the document's edits.
#[test]
fn undo_changes_when_a_document_has_unsaved_changes_should_ask_to_save_it_first() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();
    let document = changes.git.shell.open_document(&work_path("a.txt"));
    document.update(&mut changes.git.shell.context, |view, context| view.set_dirty(true, context));
    changes.git.shell.context.run_until_parked();

    // Act
    changes.run("git.undo-changes", &[("path", &path)]);
    let first = question(&changes);
    let first_labels = answer_labels(&changes);
    let canceled = answer(&mut changes, "cancel");
    let after_cancel = (question(&changes).get("id").cloned(), changes.git.shell.next_operation().is_none());
    changes.run("git.undo-changes", &[("path", &path)]);
    answer(&mut changes, "dont-save");
    let second = question(&changes);
    let still_dirty = changes.git.shell.context.read(|app| document.read(app).has_unsaved_changes());
    answer(&mut changes, "undo");
    let still_dirty_after_undo = changes.git.shell.context.read(|app| document.read(app).has_unsaved_changes());

    // Assert
    assert_eq!(first.get("kind"), Some(&json!("git.save-before-undo")), "{first}");
    assert!(first_labels.iter().any(|label| label.contains("Undo")), "{first_labels:?}");
    assert_eq!(first_labels.last().map(String::as_str), Some("Cancel"));
    assert!(matches!(canceled, CommandOutcome::Completed), "{canceled:?}");
    assert_eq!(after_cancel, (Some(Value::Null), true));
    assert_eq!(second.get("kind"), Some(&json!("git.undo-changes")), "{second}");
    assert!(still_dirty, "the document keeps its unsaved edits");
    assert!(still_dirty_after_undo, "undoing does not save a document whose changes were not saved");
    assert_eq!(started_undo(&changes), Some((vec!["a.txt".to_owned()], Vec::new())));
}

/// Covers GITBASE-063 and QUESTION-022: what the undo question named is checked again when it is answered; when the changes changed meanwhile, nothing
/// happens and the question is shown again with the new facts.
#[test]
fn undo_changes_when_the_changes_changed_while_asked_should_ask_again_with_the_new_facts() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    changes.run_on("git.select-change", "changes", "");
    changes.run("git.undo-changes", &[]);
    let first_number = question_number(&changes);
    let new_files = vec![new_file("a.txt"), modified("b.txt")];
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_with(new_files)))).expect("the repository is read");

    // Act
    answer(&mut changes, "undo");
    let second = question(&changes);
    let started_nothing = changes.git.shell.next_operation().is_none();
    answer(&mut changes, "undo");

    // Assert
    assert_eq!(second.get("kind"), Some(&json!("git.undo-changes")), "{second}");
    assert_ne!(second.get("id").map(Value::to_string), Some(first_number));
    assert_eq!(second.get("itemCount"), Some(&json!(2)), "{second}");
    assert!(started_nothing, "nothing happened while the facts had changed");
    assert_eq!(started_undo(&changes), Some((vec!["b.txt".to_owned()], vec!["a.txt".to_owned()])));
}

/// Covers GITBASE-087 and ADR 0006: an agent without the permission Discard Unsaved Work cannot undo changes, and no question opens.
#[test]
fn undo_changes_when_an_agent_asks_without_the_permission_should_refuse_and_ask_nothing() {
    // Arrange
    let changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();

    // Act
    let outcome = changes.git.shell.context.update(|app| run_as_agent(app, "git.undo-changes", &[("path", &path)]));

    // Assert
    let CommandOutcome::Failed { message } = outcome else { panic!("the command is refused: {outcome:?}") };
    assert!(message.contains("Discard Unsaved Work"), "message: {message}");
    assert_eq!(question(&changes).get("id"), Some(&Value::Null));
    assert!(changes.git.shell.next_operation().is_none());
}

/// Covers GITBASE-051, GITBASE-053 and GITCHANGES-062: the setting that switches off the prompt for documents Git reads does not switch off the prompt
/// before undoing changes, which can replace files.
#[test]
fn undo_changes_when_asking_is_switched_off_should_still_ask_to_save_the_document_first() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();
    let document = changes.git.shell.open_document(&work_path("a.txt"));
    document.update(&mut changes.git.shell.context, |view, context| view.set_dirty(true, context));
    changes.git.shell.context.update(|app| SettingsRegistry::set(app, &rustide_git::ASK_BEFORE_USING_UNSAVED_FILES, false));
    changes.git.shell.context.run_until_parked();

    // Act
    changes.run("git.undo-changes", &[("path", &path)]);
    let first = question(&changes);
    let labels = answer_labels(&changes);
    answer(&mut changes, "dont-save");
    let second = question(&changes);
    answer(&mut changes, "undo");

    // Assert
    assert_eq!(first.get("kind"), Some(&json!("git.save-before-undo")), "{first}");
    assert_eq!(labels.last().map(String::as_str), Some("Cancel"));
    assert_eq!(second.get("kind"), Some(&json!("git.undo-changes")), "{second}");
    assert_eq!(started_undo(&changes), Some((vec!["a.txt".to_owned()], Vec::new())));
}

/// Covers GITCHANGES-062 and GITBASE-061: undoing a new file by its path asks with its name and that it will be deleted into the recycle bin, and the
/// operation deletes only it.
#[test]
fn undo_changes_when_a_new_file_is_undone_should_ask_and_delete_it_into_the_bin() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![new_file("new.txt")]).expect("the window opens");
    let path = work_path("new.txt").to_string_lossy().into_owned();

    // Act
    changes.run("git.undo-changes", &[("path", &path)]);
    let shown = question(&changes);
    let text =
        format!("{} {}", shown.get("question").and_then(Value::as_str).unwrap_or_default(), shown.get("note").and_then(Value::as_str).unwrap_or_default());
    answer(&mut changes, "undo");

    // Assert
    assert_eq!(shown.get("kind"), Some(&json!("git.undo-changes")));
    assert_eq!(shown.get("itemCount"), Some(&json!(1)));
    assert!(text.contains("new.txt") && text.contains("deleted"), "the question says the new file is deleted: {text}");
    assert!(text.to_lowercase().contains(&RecycleBin::name().to_lowercase()), "it says where it goes: {text}");
    assert_eq!(started_undo(&changes), Some((Vec::new(), vec!["new.txt".to_owned()])));
}

/// Covers GITBASE-084, GITBASE-087 and QUESTION-062: the person starts an undo, and an agent who answers the question needs Discard Unsaved Work to go on;
/// the way out is open to the agent.
#[test]
fn undo_changes_when_an_agent_answers_the_question_should_refuse_undo_without_the_permission_and_allow_cancel() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt")]).expect("the window opens");
    let path = work_path("a.txt").to_string_lossy().into_owned();
    changes.run("git.undo-changes", &[("path", &path)]);
    let number = question_number(&changes);

    // Act
    let refused = changes.git.shell.context.update(|app| run_as_agent(app, "window.answer-question", &[("question", &number), ("answer", "undo")]));
    let still_open = question(&changes).get("id").map(Value::to_string);
    let canceled = changes.git.shell.context.update(|app| run_as_agent(app, "window.answer-question", &[("question", &number), ("answer", "cancel")]));

    // Assert
    match refused {
        CommandOutcome::Failed { message } => assert!(message.contains("Discard Unsaved Work"), "{message}"),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("undoing is refused to the agent: {other:?}"),
    }
    assert_eq!(still_open, Some(number), "the question stays open for the person");
    assert!(matches!(canceled, CommandOutcome::Completed), "{canceled:?}");
    assert_eq!(question(&changes).get("id"), Some(&Value::Null));
    assert!(changes.git.shell.next_operation().is_none());
}
