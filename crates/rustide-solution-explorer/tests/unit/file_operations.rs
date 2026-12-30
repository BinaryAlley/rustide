//! Unit tests for [`FileOperations`].

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui::Task;
use serde_json::{Value, json};

use super::{FileOperationKind, FileOperations, OperationResult, target_of_several};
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

/// Covers FILEOP-143 and FILEOP-213: a deletion tells of each item that failed, and that it only looks before somebody has agreed.
#[test]
fn to_json_when_several_items_could_not_be_deleted_should_name_each_with_its_reason() {
    // Arrange
    let failure = |name: &str| CreationFailure { item: name.to_owned(), reason: format!("{name} is in use."), message: String::new() };
    let mut operations = FileOperations::default();
    operations.start(FileOperationKind::Delete, "3 items".to_owned(), 3, Arc::default(), Task::ready(()));
    let before = operations.long_text();

    // Act
    operations.begin(2);
    let after = operations.long_text();
    operations.fail_several(vec![failure("A.cs"), failure("B.cs")], Vec::new());

    // Assert
    assert_eq!((before.as_str(), after.as_str()), ("Looking at 3 items...", "Deleting 0 of 2 items..."));
    assert_eq!((last(&operations, "kind"), last(&operations, "total"), last(&operations, "result")), (json!("delete"), json!(2), json!("failed")));
    let expected = json!([{ "item": "A.cs", "reason": "A.cs is in use." }, { "item": "B.cs", "reason": "B.cs is in use." }]);
    assert_eq!(last(&operations, "failures"), expected);
    assert!(!operations.is_running());
}

/// Covers FILEOP-213: what a drop does has kinds of its own, and says how far it is.
#[test]
fn to_json_when_items_are_brought_without_the_clipboard_should_name_the_kind() {
    let cases = [
        (FileOperationKind::MoveTo, "move-to", "Moving 0 of 2 items..."),
        (FileOperationKind::CopyTo, "copy-to", "Copying 0 of 2 items..."),
        (FileOperationKind::LinkTo, "link-to", "Linking 0 of 2 items..."),
    ];
    for (kind, name, text) in cases {
        // Arrange
        let mut operations = FileOperations::default();

        // Act
        operations.start(kind, "Sample.Library".to_owned(), 1, Arc::default(), Task::ready(()));
        let before = operations.long_text();
        operations.begin(2);

        // Assert
        assert_eq!((last(&operations, "kind"), before.as_str()), (json!(name), "Looking at the files..."));
        assert_eq!((operations.long_text().as_str(), operations.unnamed_long_text().as_str()), (text, text));
    }
}

/// Covers FILEOP-170: taking links out of a project is an operation with a kind of its own.
#[test]
fn to_json_when_links_are_removed_should_name_the_kind() {
    // Arrange
    let mut operations = FileOperations::default();

    // Act
    operations.start(FileOperationKind::RemoveLinks, "Sample.Library/Order.cs".to_owned(), 1, Arc::default(), Task::ready(()));

    // Assert
    assert_eq!((last(&operations, "kind"), operations.long_text()), (json!("remove-links"), "Removing Sample.Library/Order.cs...".to_owned()));
}

/// Covers FILEOP-213: the target of an operation on several items names the first ones and counts the others.
#[test]
fn target_of_several_when_there_are_many_should_name_the_first_ones() {
    for (count, expected) in [(1, "0.cs"), (3, "0.cs, 1.cs, 2.cs"), (5, "0.cs, 1.cs, 2.cs and 2 more")] {
        // Act
        let target = target_of_several((0..count).map(|index: usize| format!("{index}.cs")));

        // Assert
        assert_eq!(target, expected);
    }
}
