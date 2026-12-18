//! Integration tests for [`NavigationHistory`] and [`NavigationPlace`].

use std::path::{Path, PathBuf};

use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_workspace::{NavigationHistory, NavigationPlace};

/// A document of our own.
const CUSTOMER: &str = "C:/code/Shop/Customer.cs";

/// A second document of our own.
const ORDER: &str = "C:/code/Shop/Order.cs";

/// A third document of our own.
const INVOICE: &str = "C:/code/Shop/Invoice.cs";

/// A fourth document of our own.
const RECEIPT: &str = "C:/code/Shop/Receipt.cs";

/// The Solution Explorer's tool window identifier.
const SOLUTION_EXPLORER: &str = "solution-explorer";

/// Returns the place in the document at `path` at `line` and `column`, both counted from 0.
fn place_in(path: &str, line: usize, column: usize) -> NavigationPlace {
    NavigationPlace::Document { path: PathBuf::from(path), position: TextPosition::new(LineIndex::new(line), ByteOffset::new(column)) }
}

/// Returns a history holding `places`, recorded as jumps from nowhere, oldest first, with the last one current.
fn history_of(places: &[NavigationPlace]) -> NavigationHistory {
    let mut history = NavigationHistory::new();
    for place in places {
        history.record_jump(None, place.clone());
    }
    history
}

/// Covers NAVHIST-003 and NAVHIST-037: an empty history.
#[test]
fn new_when_called_should_hold_no_place_and_allow_neither_direction() {
    // Act
    let history = NavigationHistory::new();

    // Assert
    assert_eq!(history.places(), Vec::<NavigationPlace>::new());
    assert_eq!(history.current_index(), None);
    assert_eq!(history.current(), None);
    assert!(!history.can_navigate_backward(), "the empty history edge case");
    assert!(!history.can_navigate_forward(), "the empty history edge case");
}

/// Covers NAVHIST-003 and NAVHIST-020: opening the first document.
#[test]
fn record_jump_when_nothing_was_open_should_hold_the_place_reached_as_the_only_and_current_place() {
    // Arrange
    let mut history = NavigationHistory::new();

    // Act
    history.record_jump(None, place_in(CUSTOMER, 0, 0));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0)]);
    assert_eq!(history.current(), Some(&place_in(CUSTOMER, 0, 0)));
    assert!(!history.can_navigate_backward(), "the one-place edge case: Navigate Backward is disabled");
    assert!(!history.can_navigate_forward());
}

/// Covers NAVHIST-020 and NAVHIST-021: opening a second document drops a place on the old one and one on the new one.
#[test]
fn record_jump_when_the_place_left_is_near_the_current_place_should_replace_it_and_add_the_place_reached() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0)]);

    // Act
    history.record_jump(Some(place_in(CUSTOMER, 4, 2)), place_in(ORDER, 0, 0));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 4, 2), place_in(ORDER, 0, 0)], "the place left replaces the current place, 4 lines apart");
    assert_eq!(history.current(), Some(&place_in(ORDER, 0, 0)));
    assert!(history.can_navigate_backward());
    assert!(!history.can_navigate_forward());
}

/// Covers NAVHIST-021: the 11-line distance decides between replacing the current place and adding the place left.
#[test]
fn record_jump_when_the_place_left_is_in_the_same_document_should_add_it_only_from_11_lines_away() {
    // Arrange
    let cases = [
        ("10 lines below", 30, vec![place_in(CUSTOMER, 30, 0), place_in(ORDER, 0, 0)]),
        ("10 lines above", 10, vec![place_in(CUSTOMER, 10, 0), place_in(ORDER, 0, 0)]),
        ("11 lines below", 31, vec![place_in(CUSTOMER, 20, 0), place_in(CUSTOMER, 31, 0), place_in(ORDER, 0, 0)]),
        ("11 lines above", 9, vec![place_in(CUSTOMER, 20, 0), place_in(CUSTOMER, 9, 0), place_in(ORDER, 0, 0)]),
    ];

    for (case, line_left, expected) in cases {
        let mut history = history_of(&[place_in(CUSTOMER, 20, 0)]);

        // Act
        history.record_jump(Some(place_in(CUSTOMER, line_left, 0)), place_in(ORDER, 0, 0));

        // Assert
        assert_eq!(history.places(), expected, "case: {case}");
        assert_eq!(history.current(), Some(&place_in(ORDER, 0, 0)), "case: {case}");
    }
}

/// Covers NAVHIST-021: a place left in another document than the current place's is a place of its own.
#[test]
fn record_jump_when_the_place_left_is_in_another_document_should_add_it_after_the_current_place() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0)]);

    // Act
    history.record_jump(Some(place_in(ORDER, 5, 0)), place_in(INVOICE, 0, 0));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(ORDER, 5, 0), place_in(INVOICE, 0, 0)]);
    assert_eq!(history.current_index(), Some(2));
}

/// Covers NAVHIST-021: every place Navigate Forward could still reach is dropped.
#[test]
fn record_jump_when_places_are_ahead_should_drop_them() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0), place_in(INVOICE, 0, 0)]);
    history.navigate_backward(None);
    history.navigate_backward(None);

    // Act
    history.record_jump(Some(place_in(CUSTOMER, 0, 0)), place_in(RECEIPT, 0, 0));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(RECEIPT, 0, 0)]);
    assert_eq!(history.current(), Some(&place_in(RECEIPT, 0, 0)));
    assert!(!history.can_navigate_forward());
}

/// Covers NAVHIST-021: a place equal to the current one, in the same document on the same line, is not added again.
#[test]
fn record_jump_when_the_place_reached_is_on_the_current_line_should_not_add_it_again() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 7, 0)]);

    // Act
    history.record_jump(Some(place_in(CUSTOMER, 7, 0)), place_in(CUSTOMER, 7, 12));

    // Assert
    assert_eq!(history.places().len(), 1, "places: {:?}", history.places());
    assert_eq!(history.current_index(), Some(0));
}

/// Covers NAVHIST-021: two different places in the same document are two places.
#[test]
fn record_jump_when_the_place_reached_is_far_away_in_the_same_document_should_hold_both_places() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0)]);

    // Act
    history.record_jump(Some(place_in(CUSTOMER, 0, 0)), place_in(CUSTOMER, 40, 0));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(CUSTOMER, 40, 0)]);
}

/// Covers NAVHIST-020 and NAVHIST-024: activating a tool window records the place left and the tool window.
#[test]
fn record_jump_when_a_tool_window_is_activated_should_add_it_after_the_place_left() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0)]);
    let explorer = NavigationPlace::ToolWindow { tool_window: SOLUTION_EXPLORER, selected_item: Some("Shop/Customer.cs".to_owned()) };

    // Act
    history.record_jump(Some(place_in(CUSTOMER, 30, 0)), explorer.clone());

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(CUSTOMER, 30, 0), explorer.clone()]);
    assert_eq!(history.current(), Some(&explorer));
}

/// Covers NAVHIST-024: opening a file from a tool window records the tool window with the item selected there, then
/// the document, and the tool window shows once even when its selection changed since it was activated.
#[test]
fn record_jump_when_a_file_is_opened_from_the_current_tool_window_should_record_its_selection_then_the_document() {
    // Arrange
    let activated = NavigationPlace::ToolWindow { tool_window: SOLUTION_EXPLORER, selected_item: Some("Shop".to_owned()) };
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), activated]);
    let opened_from = NavigationPlace::ToolWindow { tool_window: SOLUTION_EXPLORER, selected_item: Some("Shop/Order.cs".to_owned()) };

    // Act
    history.record_jump(Some(opened_from.clone()), place_in(ORDER, 0, 0));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), opened_from, place_in(ORDER, 0, 0)], "the operator saw two places: the panel, then the file");
}

/// Covers NAVHIST-020: a single caret movement is a jump only when it ends 11 or more lines away.
#[test]
fn record_caret_movement_when_the_caret_moves_should_record_only_moves_of_11_lines_or_more() {
    // Arrange
    let cases = [
        ("10 lines down", 30, 1),
        ("10 lines up", 10, 1),
        ("11 lines down", 31, 2),
        ("11 lines up", 9, 2),
        ("to the last of 1,000 lines", 999, 2),
        ("to the first line", 0, 2),
    ];

    for (case, line, expected_count) in cases {
        let mut history = history_of(&[place_in(CUSTOMER, 20, 0)]);

        // Act
        history.record_caret_movement(place_in(CUSTOMER, 20, 0), place_in(CUSTOMER, line, 0));

        // Assert
        assert_eq!(history.places().len(), expected_count, "case: {case}: {:?}", history.places());
        if expected_count == 2 {
            assert_eq!(history.current(), Some(&place_in(CUSTOMER, line, 0)), "case: {case}");
        }
    }
}

/// Covers NAVHIST-020: a run of arrow key presses is not a jump, however far it goes.
#[test]
fn record_caret_movement_when_many_short_moves_add_up_to_a_long_way_should_record_nothing() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0)]);

    for line in 0..40 {
        // Act
        history.record_caret_movement(place_in(CUSTOMER, line, 0), place_in(CUSTOMER, line + 1, 0));
    }

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0)]);
}

/// Covers NAVHIST-020 and NAVHIST-021: a jump after the caret walked away records where it was, not where the current
/// place was recorded.
#[test]
fn record_caret_movement_when_the_caret_walked_away_first_should_record_where_it_left_from() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0)]);

    // Act
    history.record_caret_movement(place_in(CUSTOMER, 25, 0), place_in(CUSTOMER, 90, 0));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(CUSTOMER, 25, 0), place_in(CUSTOMER, 90, 0)]);
}

/// Covers NAVHIST-020: an edit near the current place records nothing.
#[test]
fn record_edit_when_the_edit_is_fewer_than_11_lines_from_the_current_place_should_record_nothing() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 20, 0)]);

    // Act
    history.record_edit(place_in(ORDER, 30, 4));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(ORDER, 20, 0)]);
}

/// Covers NAVHIST-020: an edit 11 or more lines from the current place, or in another document, records its place.
#[test]
fn record_edit_when_the_edit_is_far_from_the_current_place_should_record_its_place() {
    // Arrange
    let cases = [("11 lines below in the same document", place_in(ORDER, 31, 4)), ("in another document", place_in(INVOICE, 2, 0))];

    for (case, edit) in cases {
        let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 20, 0)]);

        // Act
        history.record_edit(edit.clone());

        // Assert
        assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(ORDER, 20, 0), edit.clone()], "case: {case}");
        assert_eq!(history.current(), Some(&edit), "case: {case}");
    }
}

/// Covers NAVHIST-003 and NAVHIST-030: with no older place, Navigate Backward goes nowhere.
#[test]
fn navigate_backward_when_the_current_place_is_the_oldest_should_return_none_and_change_nothing() {
    // Arrange
    let cases = [("empty", Vec::new()), ("one place", vec![place_in(CUSTOMER, 0, 0)])];

    for (case, places) in cases {
        let mut history = history_of(&places);

        // Act
        let reached = history.navigate_backward(None);

        // Assert
        assert_eq!(reached, None, "case: {case}");
        assert_eq!(history.places(), places, "case: {case}");
    }
}

/// Covers NAVHIST-003 and NAVHIST-030.
#[test]
fn navigate_backward_when_an_older_place_exists_should_make_it_current_and_return_it() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0)]);

    // Act
    let reached = history.navigate_backward(None);

    // Assert
    assert_eq!(reached, Some(place_in(CUSTOMER, 0, 0)));
    assert_eq!(history.current_index(), Some(0));
    assert!(!history.can_navigate_backward());
    assert!(history.can_navigate_forward());
}

/// Covers NAVHIST-030: the current place is first updated to the caret, so that Navigate Forward returns there.
#[test]
fn navigate_backward_when_the_caret_moved_since_the_current_place_was_recorded_should_update_the_current_place_first() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0)]);

    // Act
    let reached = history.navigate_backward(Some(place_in(ORDER, 30, 6)));

    // Assert
    assert_eq!(reached, Some(place_in(CUSTOMER, 0, 0)));
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(ORDER, 30, 6)]);
    assert_eq!(history.navigate_forward(None), Some(place_in(ORDER, 30, 6)));
}

/// Covers NAVHIST-031.
#[test]
fn navigate_forward_when_the_current_place_is_the_newest_should_return_none_and_change_nothing() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0)]);

    // Act
    let reached = history.navigate_forward(None);

    // Assert
    assert_eq!(reached, None);
    assert_eq!(history.current_index(), Some(1));
}

/// Covers NAVHIST-031.
#[test]
fn navigate_forward_when_a_newer_place_exists_should_make_it_current_and_return_it() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0), place_in(INVOICE, 0, 0)]);
    history.navigate_backward(None);
    history.navigate_backward(None);

    // Act
    let reached = history.navigate_forward(None);

    // Assert
    assert_eq!(reached, Some(place_in(ORDER, 0, 0)));
    assert_eq!(history.current_index(), Some(1));
    assert!(history.can_navigate_backward());
    assert!(history.can_navigate_forward());
}

/// Covers NAVHIST-022: navigating only moves through the places already recorded.
#[test]
fn navigate_backward_and_forward_when_run_should_record_nothing() {
    // Arrange
    let places = [place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0), place_in(INVOICE, 0, 0)];
    let mut history = history_of(&places);

    // Act
    history.navigate_backward(None);
    history.navigate_backward(None);
    history.navigate_forward(None);

    // Assert
    assert_eq!(history.places(), places);
    assert_eq!(history.current_index(), Some(1));
}

/// Covers NAVHIST-013: choosing a place goes straight there, and the places passed over stay on their side.
#[test]
fn go_to_when_an_older_place_is_chosen_should_make_it_current_and_keep_every_place() {
    // Arrange
    let places = [place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0), place_in(INVOICE, 0, 0)];
    let mut history = history_of(&places);

    // Act
    let reached = history.go_to(0, None);

    // Assert
    assert_eq!(reached, Some(place_in(CUSTOMER, 0, 0)));
    assert_eq!(history.places(), places);
    assert_eq!(history.current_index(), Some(0));
    assert_eq!(history.navigate_forward(None), Some(place_in(ORDER, 0, 0)), "the place passed over is the next one forward");
}

/// Covers NAVHIST-013: choosing a newer place, as Navigate Forward several times would.
#[test]
fn go_to_when_a_newer_place_is_chosen_should_make_it_current() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0), place_in(INVOICE, 0, 0)]);
    history.go_to(0, None);

    // Act
    let reached = history.go_to(2, None);

    // Assert
    assert_eq!(reached, Some(place_in(INVOICE, 0, 0)));
    assert_eq!(history.current_index(), Some(2));
    assert!(!history.can_navigate_forward());
}

/// Covers NAVHIST-013: choosing the current place returns the caret to it.
#[test]
fn go_to_when_the_current_place_is_chosen_should_return_it_unchanged_by_the_caret() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 3, 0)]);

    // Act
    let reached = history.go_to(1, Some(place_in(ORDER, 8, 2)));

    // Assert
    assert_eq!(reached, Some(place_in(ORDER, 3, 0)));
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(ORDER, 3, 0)]);
}

/// Covers NAVHIST-013 and NAVHIST-040: a place that does not exist cannot be chosen.
#[test]
fn go_to_when_the_index_is_past_the_last_place_should_return_none_and_change_nothing() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0)]);

    // Act
    let reached = history.go_to(2, None);

    // Assert
    assert_eq!(reached, None);
    assert_eq!(history.current_index(), Some(1));
    assert_eq!(history.places().len(), 2);
}

/// Covers NAVHIST-023: text inserted or deleted above a place moves it with its code; edits below it and edits in other
/// documents leave it where it is.
#[test]
fn map_through_edit_when_text_changes_around_places_should_keep_them_on_the_same_code() {
    // Arrange
    let at = |line: usize, column: usize| TextPosition::new(LineIndex::new(line), ByteOffset::new(column));
    let cases = [
        ("three lines inserted above", at(2, 0)..at(2, 0), at(5, 0), place_in(CUSTOMER, 10, 4), place_in(CUSTOMER, 13, 4)),
        ("four lines deleted above", at(2, 0)..at(6, 0), at(2, 0), place_in(CUSTOMER, 10, 4), place_in(CUSTOMER, 6, 4)),
        ("an edit below", at(20, 0)..at(25, 0), at(20, 0), place_in(CUSTOMER, 10, 4), place_in(CUSTOMER, 10, 4)),
        ("an edit later on the same line", at(10, 8)..at(10, 9), at(10, 12), place_in(CUSTOMER, 10, 4), place_in(CUSTOMER, 10, 4)),
        ("two bytes replaced by five earlier on the same line", at(10, 0)..at(10, 2), at(10, 5), place_in(CUSTOMER, 10, 8), place_in(CUSTOMER, 10, 11)),
        ("two lines inserted earlier on the same line", at(10, 2)..at(10, 2), at(12, 4), place_in(CUSTOMER, 10, 8), place_in(CUSTOMER, 12, 10)),
    ];

    for (case, replaced, new_end, place, expected) in cases {
        let mut history = history_of(&[place, place_in(ORDER, 10, 4)]);

        // Act
        history.map_through_edit(Path::new(CUSTOMER), replaced, new_end);

        // Assert
        assert_eq!(history.places(), [expected, place_in(ORDER, 10, 4)], "case: {case}");
    }
}

/// Covers NAVHIST-023: when the text around a place is deleted, the place moves to where the deletion was.
#[test]
fn map_through_edit_when_the_text_around_a_place_is_deleted_should_move_it_to_the_deletion() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 10, 4), place_in(ORDER, 0, 0)]);
    let deleted = TextPosition::new(LineIndex::new(8), ByteOffset::new(2))..TextPosition::new(LineIndex::new(12), ByteOffset::new(0));

    // Act
    history.map_through_edit(Path::new(CUSTOMER), deleted, TextPosition::new(LineIndex::new(8), ByteOffset::new(2)));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 8, 2), place_in(ORDER, 0, 0)]);
}

/// Covers NAVHIST-036: closing the current place's document makes the newest remaining place before it current.
#[test]
fn remove_document_when_the_current_place_is_removed_should_make_the_newest_place_before_it_current() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0), place_in(INVOICE, 0, 0)]);

    // Act
    history.remove_document(Path::new(INVOICE));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0)]);
    assert_eq!(history.current(), Some(&place_in(ORDER, 0, 0)));
}

/// Covers NAVHIST-036: with no place left before the current one, the oldest remaining place becomes current.
#[test]
fn remove_document_when_no_place_is_left_before_the_current_one_should_make_the_oldest_remaining_place_current() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0), place_in(INVOICE, 0, 0)]);
    history.go_to(0, None);

    // Act
    history.remove_document(Path::new(CUSTOMER));

    // Assert
    assert_eq!(history.places(), [place_in(ORDER, 0, 0), place_in(INVOICE, 0, 0)]);
    assert_eq!(history.current(), Some(&place_in(ORDER, 0, 0)));
}

/// Covers NAVHIST-036: every place of the closed document goes, and the current place stays current when it is not one.
#[test]
fn remove_document_when_the_document_has_several_places_should_remove_them_all_and_keep_the_current_place() {
    // Arrange
    let mut history =
        history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0), place_in(CUSTOMER, 40, 0), place_in(INVOICE, 0, 0), place_in(CUSTOMER, 80, 0)]);
    history.go_to(3, None);

    // Act
    history.remove_document(Path::new(CUSTOMER));

    // Assert
    assert_eq!(history.places(), [place_in(ORDER, 0, 0), place_in(INVOICE, 0, 0)]);
    assert_eq!(history.current(), Some(&place_in(INVOICE, 0, 0)));
}

/// Covers NAVHIST-036: two places left next to each other that are equal become one.
#[test]
fn remove_document_when_equal_places_end_up_next_to_each_other_should_merge_them() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0), place_in(CUSTOMER, 0, 0)]);

    // Act
    history.remove_document(Path::new(ORDER));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0)]);
    assert_eq!(history.current_index(), Some(0));
    assert!(!history.can_navigate_backward());
}

/// Covers NAVHIST-036: closing a document with no places changes nothing.
#[test]
fn remove_document_when_the_document_has_no_place_should_change_nothing() {
    // Arrange
    let places = [place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0)];
    let mut history = history_of(&places);

    // Act
    history.remove_document(Path::new(RECEIPT));

    // Assert
    assert_eq!(history.places(), places);
    assert_eq!(history.current_index(), Some(1));
}

/// Covers NAVHIST-036: tool window places are not a document's.
#[test]
fn remove_document_when_tool_window_places_are_held_should_keep_them() {
    // Arrange
    let explorer = NavigationPlace::ToolWindow { tool_window: SOLUTION_EXPLORER, selected_item: None };
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), explorer.clone(), place_in(ORDER, 0, 0)]);

    // Act
    history.remove_document(Path::new(ORDER));

    // Assert
    assert_eq!(history.places(), [place_in(CUSTOMER, 0, 0), explorer.clone()]);
    assert_eq!(history.current(), Some(&explorer));
}

/// Covers NAVHIST-037: closing the solution or opening another one empties the history.
#[test]
fn clear_when_places_are_held_should_empty_the_history() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 0, 0), place_in(ORDER, 0, 0)]);

    // Act
    history.clear();

    // Assert
    assert_eq!(history.places(), Vec::<NavigationPlace>::new());
    assert_eq!(history.current(), None);
    assert!(!history.can_navigate_backward());
    assert!(!history.can_navigate_forward());
}

/// Covers NAVHIST-038: a renamed or moved document keeps its places.
#[test]
fn rename_document_when_the_document_has_places_should_keep_them_under_its_new_path() {
    // Arrange
    let mut history = history_of(&[place_in(CUSTOMER, 3, 1), place_in(ORDER, 0, 0), place_in(CUSTOMER, 50, 0)]);

    // Act
    history.rename_document(Path::new(CUSTOMER), Path::new(RECEIPT));

    // Assert
    assert_eq!(history.places(), [place_in(RECEIPT, 3, 1), place_in(ORDER, 0, 0), place_in(RECEIPT, 50, 0)]);
    assert_eq!(history.current(), Some(&place_in(RECEIPT, 50, 0)));
}

/// Covers NAVHIST-035: the history has no limit, keeps its oldest place, and still goes all the way back.
#[test]
fn record_jump_when_thousands_of_places_are_recorded_should_keep_every_one() {
    // Arrange
    let place_count = 10_000;
    let mut history = NavigationHistory::new();

    // Act
    for index in 0..place_count {
        history.record_jump(None, place_in(&format!("C:/code/Shop/File{index}.cs"), 0, 0));
    }

    // Assert
    assert_eq!(history.places().len(), place_count);
    assert_eq!(history.places().first(), Some(&place_in("C:/code/Shop/File0.cs", 0, 0)), "the oldest place is kept");
    let mut steps = 0_usize;
    while history.navigate_backward(None).is_some() {
        steps += 1;
    }
    assert_eq!(steps, place_count - 1);
    assert_eq!(history.current_index(), Some(0));
}

/// Covers NAVHIST-012: the row of a place in a document is its name, then the rest of its line, trimmed, or its line
/// number when that is empty; a long detail is cut at 80 characters.
#[test]
fn row_text_when_the_place_is_in_a_document_should_name_it_and_show_the_rest_of_its_line() {
    // Arrange
    let long_line = format!("    {}  ", "x".repeat(100));
    let eighty = "y".repeat(80);
    let accented = "é".repeat(90);
    let cases = [
        ("a caret on a field name", place_in(CUSTOMER, 4, 33), "    private readonly List<Order> _orders = new();", "Customer.cs: _orders = new();".to_owned()),
        ("trimmed at both ends", place_in(CUSTOMER, 4, 0), "    private int count = 0;   ", "Customer.cs: private int count = 0;".to_owned()),
        ("an empty line", place_in(CUSTOMER, 19, 0), "", "Customer.cs: Line: 20".to_owned()),
        ("at the line's end", place_in(CUSTOMER, 0, 9), "    int x", "Customer.cs: Line: 1".to_owned()),
        ("only white space after the place", place_in(CUSTOMER, 2, 9), "    int x    ", "Customer.cs: Line: 3".to_owned()),
        ("longer than 80 characters", place_in(CUSTOMER, 5, 0), long_line.as_str(), format!("Customer.cs: {}...", "x".repeat(80))),
        ("exactly 80 characters", place_in(CUSTOMER, 5, 0), eighty.as_str(), format!("Customer.cs: {eighty}")),
        ("80 characters counted, not bytes", place_in(CUSTOMER, 5, 0), accented.as_str(), format!("Customer.cs: {}...", "é".repeat(80))),
    ];

    for (case, place, line_text, expected) in cases {
        // Act
        let text = place.row_text("Customer.cs", line_text);

        // Assert
        assert_eq!(text, expected, "case: {case}");
    }
}

/// Covers NAVHIST-012 and NAVHIST-024: the row of a tool window's place is just the tool window's title.
#[test]
fn row_text_when_the_place_is_in_a_tool_window_should_be_its_title() {
    // Arrange
    let explorer = NavigationPlace::ToolWindow { tool_window: SOLUTION_EXPLORER, selected_item: Some("Shop/Customer.cs".to_owned()) };

    // Act
    let text = explorer.row_text("Solution Explorer", "");

    // Assert
    assert_eq!(text, "Solution Explorer");
}
