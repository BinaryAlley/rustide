//! Unit tests for [`OperationList`].

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use rustide_commands::CommandOrigin;
use serde_json::{Value, json};

use crate::{
    CommitScope, GitOperation, OperationOutcome,
    operation_kind::OperationKind,
    operation_list::{OperationList, RequestedOperation},
};

/// The outcome of an operation that makes no commit.
const DONE: OperationOutcome = OperationOutcome::Succeeded { commit: None };

/// Returns a request for `operation`.
fn requested(operation: GitOperation) -> RequestedOperation {
    RequestedOperation {
        operation,
        top_folder: PathBuf::from("/work/Shop"),
        documents: Vec::new(),
        origin: CommandOrigin::User,
        typed_message: None,
        is_finishing: false,
        success_message: None,
        is_from_dialog: false,
        branch_outcome: None,
        undo_commit: None,
        claim: None,
    }
}

/// Returns a request to stage nothing.
fn staging() -> RequestedOperation {
    requested(GitOperation::Stage { paths: Vec::new() })
}

/// Returns a request for a commit.
fn commit() -> RequestedOperation {
    requested(GitOperation::Commit { message: "message".to_owned(), scope: CommitScope::Staged })
}

/// Covers GITBASE-030.
#[test]
fn start_next_when_one_runs_should_start_no_other_until_it_has_ended() {
    // Arrange
    let mut list = OperationList::default();
    let numbers = [list.add(staging()), list.add(staging())];

    // Act
    let first = list.start_next().map(|(number, _)| number);
    let meanwhile = list.start_next().map(|(number, _)| number);
    list.end(Some(DONE));
    let second = list.start_next().map(|(number, _)| number);

    // Assert
    assert_eq!((first, meanwhile, second), (Some(numbers[0]), None, Some(numbers[1])));
    assert!(!list.is_idle());
    list.end(Some(DONE));
    assert!(list.is_idle() && list.start_next().is_none());
}

/// Covers GITBASE-015, GITBASE-030 and GITBASE-033: an operation that waits for another repository is dropped, and those of the repository shown stay.
#[test]
fn drop_waiting_except_when_operations_wait_for_another_repository_should_drop_only_those() {
    // Arrange
    let mut list = OperationList::default();
    let _kept = list.add(staging());
    let mut elsewhere = staging();
    elsewhere.top_folder = PathBuf::from("/work/Other");
    let other = list.add(elsewhere);
    let _also_kept = list.add(staging());

    // Act
    let dropped = list.drop_waiting_except(Some(Path::new("/work/Shop")));

    // Assert
    assert_eq!(dropped, vec![other]);
}

/// Covers GITBASE-083: an operation counts as running until the repository was read after it.
#[test]
fn take_over_when_the_repository_was_not_read_since_should_return_nothing_yet() {
    // Arrange
    let mut list = OperationList::default();
    list.add(commit());
    list.start_next();
    list.note_read();
    list.end(Some(DONE));

    // Act
    let before = list.take_over(false).len();

    // Assert
    assert_eq!(before, 0, "the read began before the operation ended");
    assert!(list.check_can_start(OperationKind::Stage).is_err());
    list.note_read();
    assert_eq!(list.take_over(false).len(), 1);
    assert_eq!(list.check_can_start(OperationKind::Stage), Ok(()));
    assert_eq!(list.running_to_json(), Value::Null);
}

/// Covers GITBASE-085, "While that is looked up", and GITBASE-030: an operation whose paths are looked up counts as going on, holds up what may not wait for
/// it, and starts under its number afterwards.
#[test]
fn begin_look_up_when_the_look_up_ends_should_count_as_going_on_until_the_operation_starts_under_its_number() {
    // Arrange
    let mut list = OperationList::default();

    // Act
    let number = list.begin_look_up(OperationKind::Stage, Path::new("/work/Shop"));

    // Assert
    assert!(list.is_looking_up() && !list.is_idle() && list.start_next().is_none());
    assert_eq!(list.running_to_json().get("number"), Some(&json!(number)));
    assert_eq!(list.check_look_ups(OperationKind::Stage), Ok(()));
    assert!(list.check_look_ups(OperationKind::Commit).is_err_and(|problem| problem.contains(&format!("(operation {number})"))));
    list.end_look_up(number);
    assert!(!list.is_looking_up() && list.is_idle());
    assert_eq!(list.check_look_ups(OperationKind::Commit), Ok(()));
    assert_eq!(list.add_as(Some(number), staging()), number);
    assert_eq!(list.start_next().map(|(started, _)| started), Some(number));
    assert_eq!(list.add_as(None, staging()), number + 1);
}

/// Covers GITBASE-085: an operation that a question came before ends as asked, without a problem.
#[test]
fn record_asked_when_a_question_comes_first_should_end_the_operation_as_asked() {
    // Arrange
    let mut list = OperationList::default();
    let number = list.begin_look_up(OperationKind::UndoChanges, Path::new("/work/Shop"));

    // Act
    list.record_asked(number);

    // Assert
    let records = list.records_to_json();
    assert_eq!((records.pointer("/0/result"), records.pointer("/0/problem")), (Some(&json!("asked")), Some(&Value::Null)));
}

/// Covers GITBASE-032.
#[test]
fn cancel_when_called_twice_should_ask_the_operation_only_once() {
    // Arrange
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asked);
    let mut list = OperationList::default();
    list.add(commit());
    list.start_next();
    let before = list.check_can_cancel();
    list.set_canceller(Some(Box::new(move || {
        counted.fetch_add(1, Ordering::SeqCst);
    })));
    let can_cancel = list.running_to_json().get("canCancel").cloned();

    // Act
    let is_asked = [list.cancel(), list.cancel()];

    // Assert
    assert!(before.is_err(), "it has not begun yet");
    assert_eq!(can_cancel, Some(json!(true)));
    assert_eq!((is_asked, asked.load(Ordering::SeqCst)), ([true, false], 1));
    assert!(list.check_can_cancel().is_err());
    assert_eq!(list.running_to_json().get("canCancel"), Some(&json!(false)));
}

/// Covers GITBASE-082.
#[test]
fn record_when_operations_have_ended_should_tell_how_each_went() {
    // Arrange
    let mut list = OperationList::default();
    let numbers = [list.add(commit()), list.add(commit()), list.add(commit()), list.add(commit())];

    // Act
    list.record(numbers[0], Some(&DONE), None);
    list.record(numbers[1], Some(&OperationOutcome::Cancelled), None);
    list.record(numbers[2], None, Some("the problem".to_owned()));

    // Assert
    let records = list.records_to_json();
    let results = ["/0/result", "/1/result", "/2/result", "/3/result"].map(|pointer| records.pointer(pointer).cloned().unwrap_or_default());
    assert_eq!(results, ["succeeded", "cancelled", "failed", "running"]);
    assert_eq!(records.pointer("/2/problem"), Some(&json!("the problem")));
}
