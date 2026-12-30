//! Unit tests for [`FormattingOperations`].

use gpui::TestAppContext;
use rustide_language::{ImportsLeftUndone, ImportsReport};
use serde_json::{Value, json};

use crate::formatting_operations::{FormattingOperations, FormattingStatus, KEPT_OPERATIONS};

/// Covers FORMAT-017: the state has the last operations only, and what comes of an older one changes nothing.
#[test]
fn start_when_there_are_many_operations_should_keep_the_last_ones() {
    // Arrange
    let context = TestAppContext::single();
    let first = context.update(FormattingOperations::start);

    // Act
    let last = context.update(|app| (0..KEPT_OPERATIONS).map(|_| FormattingOperations::start(app)).last());
    context.update(|app| FormattingOperations::set_status(app, first, FormattingStatus::Finished(3)));

    // Assert
    let state = context.read(FormattingOperations::state);
    let operations = state.get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
    let numbers: Vec<Option<u64>> = operations.iter().map(|operation| operation.get("operation").and_then(Value::as_u64)).collect();
    assert_eq!(numbers.len(), KEPT_OPERATIONS);
    assert!(!numbers.contains(&Some(first)), "{numbers:?}");
    assert_eq!(numbers.last(), Some(&last));
    assert!(operations.iter().all(|operation| operation.get("status") == Some(&json!("running"))), "{operations:?}");
}

/// Covers FORMAT-017: before the first command the state has no operations.
#[test]
fn state_when_nothing_was_formatted_should_have_no_operations() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let state = context.read(FormattingOperations::state);

    // Assert
    assert_eq!(state, json!({ "operations": [] }));
}

/// Covers USINGS-034 and USINGS-042: a finished run for using directives has how many were removed, and the names of what was not done.
#[test]
fn state_when_using_directives_were_organized_should_tell_what_was_left_undone() {
    // Arrange
    let context = TestAppContext::single();
    let number = context.update(FormattingOperations::start);
    let left_undone = vec![
        ImportsLeftUndone::NoProject,
        ImportsLeftUndone::MissingReferences,
        ImportsLeftUndone::Errors,
        ImportsLeftUndone::OtherProjects,
        ImportsLeftUndone::PreprocessorDirectives,
    ];

    // Act
    let status = FormattingStatus::Organized(4, ImportsReport { removed_count: 2, left_undone });
    context.update(|app| FormattingOperations::set_status(app, number, status));

    // Assert
    let expected = json!({
        "operation": number,
        "status": "finished",
        "changedLineCount": 4,
        "message": null,
        "removedCount": 2,
        "leftUndone": ["noProject", "missingReferences", "errors", "otherProjects", "preprocessorDirectives"],
    });
    assert_eq!(context.read(FormattingOperations::state), json!({ "operations": [expected] }));
}
