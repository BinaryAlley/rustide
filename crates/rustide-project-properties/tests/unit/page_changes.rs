//! Unit tests for [`PageChanges`] and [`PageWrite`].

use std::path::Path;

use serde_json::json;

use super::*;
use crate::{property_change::PropertyWork, property_table::find_row};

/// Returns the change that takes the row `id` out of the file.
fn change(id: &str) -> PropertyChange {
    PropertyChange { row: find_row(id).expect("the table has the row"), work: PropertyWork::Reset { pairs: None } }
}

/// Returns what writing `before` as `after` came to.
fn written(before: &str, after: &str) -> WrittenFile {
    let file = ProjectFile::read(Path::new("River.Gate.csproj"), after).expect("the text is a project");
    WrittenFile { before: before.to_owned(), after: after.to_owned(), file }
}

/// Covers PROJPROP-031: a change can be taken back and made again, and another one after that ends the way forward.
#[test]
fn note_written_when_changes_and_steps_follow_should_keep_the_way_back() {
    // Arrange
    let mut changes = PageChanges::default();
    let (first, second) = ("<Project />", "<Project></Project>");
    changes.note_written(&PageWrite::Change(change("nullable")), &written(first, second));
    let step = changes.steps(UndoDirection::Undo).last().cloned().expect("there is a step");

    // Act
    changes.note_written(&PageWrite::Step(UndoDirection::Undo, step), &written(second, first));
    let after_undo = (changes.free_step_count(UndoDirection::Undo), changes.free_step_count(UndoDirection::Redo));
    changes.note_written(&PageWrite::Change(change("icon")), &written(first, second));

    // Assert
    assert_eq!(after_undo, (0, 1));
    assert_eq!((changes.free_step_count(UndoDirection::Undo), changes.free_step_count(UndoDirection::Redo)), (1, 0));
    assert_eq!(changes.steps(UndoDirection::Undo).last().map(|last| last.name.to_string()), Some("Change Icon".to_owned()));
}

/// Covers PROJPROP-031: a change that changes nothing is no step.
#[test]
fn note_written_when_the_text_is_the_same_should_add_no_step() {
    // Arrange
    let mut changes = PageChanges::default();

    // Act
    changes.note_written(&PageWrite::Change(change("nullable")), &written("<Project />", "<Project />"));

    // Assert
    assert_eq!(changes.free_step_count(UndoDirection::Undo), 0);
}

/// Covers PROJPROP-031: steps that wait are not counted a second time.
#[test]
fn free_step_count_when_a_step_waits_should_leave_it_out() {
    // Arrange
    let mut changes = PageChanges::default();
    changes.note_written(&PageWrite::Change(change("nullable")), &written("<Project />", "<Project></Project>"));

    // Act
    changes.push(PageWork::Step(UndoDirection::Undo), CommandOrigin::User);

    // Assert
    assert_eq!(changes.free_step_count(UndoDirection::Undo), 0);
}

/// Covers PROJPROP-050: the state says how the last changes went.
#[test]
fn state_when_changes_ended_should_say_how() {
    // Arrange
    let mut changes = PageChanges::default();
    let numbers = ["nullable", "icon", "optimize-code"].map(|id| changes.push(PageWork::Change(change(id)), CommandOrigin::User));

    // Act
    changes.end(numbers[0], None);
    changes.end(numbers[1], Some("It is read-only.".to_owned()));

    // Assert
    let expected = [
        json!({ "number": numbers[2], "state": "writing" }),
        json!({ "number": numbers[1], "state": "failed", "reason": "It is read-only." }),
        json!({ "number": numbers[0], "state": "succeeded" }),
    ];
    assert_eq!(changes.state(), expected);
}

/// Covers PROJPROP-030: one change is written after the other.
#[test]
fn next_when_one_is_being_written_should_wait() {
    // Arrange
    let mut changes = PageChanges::default();
    let number = changes.push(PageWork::Change(change("nullable")), CommandOrigin::User);
    changes.is_writing = true;

    // Act
    let held = changes.next().map(|waiting| waiting.number);
    changes.is_writing = false;
    let begun = changes.next().map(|waiting| waiting.number);

    // Assert
    assert_eq!((held, begun, changes.is_busy()), (None, Some(number), false));
}

/// Covers PROJPROP-050: the commands of an event need the permission, also when a step brings them back.
#[test]
fn needs_when_an_event_is_written_should_name_the_permission_to_run_programs() {
    // Arrange
    let mut changes = PageChanges::default();
    let event = PageWrite::Change(change("pre-build-event"));
    changes.note_written(&event, &written("<Project />", "<Project></Project>"));
    let step = changes.steps(UndoDirection::Undo).last().cloned().expect("there is a step");

    // Act
    let needs = [event, PageWrite::Step(UndoDirection::Undo, step), PageWrite::Change(change("nullable"))].map(|write| write.needs().len());

    // Assert
    assert_eq!(needs, [1, 1, 0]);
}
