//! Unit tests for [`FileOperations`].

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui::Task;
use serde_json::{Value, json};

use super::{FileOperationKind, FileOperations, OperationResult};
use crate::item_creation::CreationFailure;

/// Returns operations of which one with `total` items runs, and what is set when it is to stop.
fn running(total: usize) -> (FileOperations, Arc<AtomicBool>) {
    let mut operations = FileOperations::default();
    let stop = Arc::new(AtomicBool::new(false));
    operations.start(FileOperationKind::AddNewFolder, "Sample.Library/".to_owned(), total, Arc::clone(&stop), Task::ready(()));
    (operations, stop)
}

/// Returns `name` of the last operation in the state.
fn last(operations: &FileOperations, name: &str) -> Value {
    let state = operations.to_json();
    let all = state.get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
    all.last().and_then(|operation| operation.get(name)).cloned().unwrap_or_default()
}

/// Covers FILEOP-004: the progress line belongs to one operation, not to the next.
#[test]
fn takes_long_when_the_operation_is_over_should_be_false_again() {
    // Arrange
    let (mut operations, _stop) = running(3);

    // Act
    let at_first = operations.takes_long();
    operations.mark_long();
    let after_a_while = operations.takes_long();
    operations.finish(OperationResult::Succeeded, None);
    operations.mark_long();

    // Assert
    assert_eq!((at_first, after_a_while, operations.takes_long(), operations.is_running()), (false, true, false, false));
}

/// Covers FILEOP-004.
#[test]
fn stop_when_an_operation_runs_should_tell_it_and_otherwise_do_nothing() {
    // Arrange
    let (mut operations, stop) = running(3);

    // Act
    let was_running = operations.stop();
    operations.finish(OperationResult::Stopped, None);
    let is_running = operations.stop();

    // Assert
    assert!(stop.load(Ordering::Relaxed));
    assert_eq!((was_running, is_running), (true, false));
    assert_eq!(last(&operations, "result"), json!("stopped"));
}

#[test]
fn progress_text_when_items_are_done_should_say_how_many_of_all() {
    for (total, done, expected) in [(1, 0, "0 of 1 item"), (10, 3, "3 of 10 items")] {
        // Arrange
        let (mut operations, _stop) = running(total);

        // Act
        operations.set_done(done);

        // Assert
        assert_eq!(operations.progress_text(), expected);
    }
    assert_eq!(FileOperations::default().progress_text(), "0 of 0 items");
}

/// Covers REFS-013: a change of references is an operation with a kind of its own.
#[test]
fn to_json_when_references_change_should_name_the_kind() {
    // Arrange
    let mut operations = FileOperations::default();

    // Act
    operations.start(FileOperationKind::ChangeProjectReferences, "Sample.Library.csproj".to_owned(), 2, Arc::default(), Task::ready(()));

    // Assert
    assert_eq!((last(&operations, "kind"), last(&operations, "total")), (json!("change-project-references"), json!(2)));
}

/// Covers FILEOP-213: each operation's number, kind, how far it came and the item that failed.
#[test]
fn to_json_when_an_operation_failed_should_name_the_item_and_the_reason() {
    // Arrange
    let (mut operations, _stop) = running(2);
    operations.set_done(1);

    // Act
    let failure = CreationFailure { item: "Data".to_owned(), reason: "no space".to_owned(), message: "Data: no space.".to_owned() };
    operations.finish(OperationResult::Failed, Some(failure));

    // Assert
    let expected = json!({
        "operations": [{
            "number": 1,
            "kind": "add-new-folder",
            "target": "Sample.Library/",
            "done": 1,
            "total": 2,
            "result": "failed",
            "failures": [{ "item": "Data", "reason": "no space" }],
        }],
    });
    assert_eq!(operations.to_json(), expected);
}

/// Covers FILEOP-213: a rename is an operation with a kind of its own.
#[test]
fn to_json_when_an_item_is_renamed_should_name_the_kind() {
    // Arrange
    let mut operations = FileOperations::default();

    // Act
    operations.start(FileOperationKind::Rename, "Sample.Library/Order.cs".to_owned(), 1, Arc::default(), Task::ready(()));

    // Assert
    assert_eq!((last(&operations, "kind"), last(&operations, "target")), (json!("rename"), json!("Sample.Library/Order.cs")));
}
