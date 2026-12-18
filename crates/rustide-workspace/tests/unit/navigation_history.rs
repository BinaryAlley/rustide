//! Unit tests for [`NavigationHistory`].

use std::path::{Path, PathBuf};

use rustide_text::{ByteOffset, LineIndex, TextPosition};

use crate::{NavigationHistory, NavigationPlace};

/// Returns the place in the document at `path` at `line` and `column`, both counted from 0.
fn place_in(path: &str, line: usize, column: usize) -> NavigationPlace {
    NavigationPlace::Document { path: PathBuf::from(path), position: TextPosition::new(LineIndex::new(line), ByteOffset::new(column)) }
}

/// Returns the place of the Solution Explorer with `selected_item` selected.
fn explorer(selected_item: &str) -> NavigationPlace {
    NavigationPlace::ToolWindow { tool_window: "solution-explorer", selected_item: Some(selected_item.to_owned()) }
}

/// Returns a history holding `places`, recorded as jumps from nowhere, oldest first, with the last one current.
fn history_of(places: &[NavigationPlace]) -> NavigationHistory {
    let mut history = NavigationHistory::new();
    for place in places {
        history.record_jump(None, place.clone());
    }
    history
}

#[test]
fn update_current_when_the_place_is_in_the_current_tool_window_should_replace_it_and_keep_the_places_ahead() {
    // Arrange
    let mut history = history_of(&[explorer("Shop"), place_in("A.cs", 0, 0)]);
    history.navigate_backward(None);

    // Act
    history.update_current(explorer("Shop/Order.cs"));

    // Assert
    assert_eq!(history.places(), [explorer("Shop/Order.cs"), place_in("A.cs", 0, 0)]);
    assert_eq!(history.current_index(), Some(0));
}

#[test]
fn update_current_when_the_place_is_elsewhere_or_the_history_is_empty_should_change_nothing() {
    // Arrange
    let cases = [("another document", vec![place_in("A.cs", 0, 0)], place_in("B.cs", 4, 0)), ("an empty history", Vec::new(), explorer("Shop"))];

    for (case, places, place) in cases {
        let mut history = history_of(&places);

        // Act
        history.update_current(place);

        // Assert
        assert_eq!(history.places(), places, "case: {case}");
    }
}

#[test]
fn navigate_backward_when_the_caret_is_in_another_document_should_keep_the_current_place() {
    // Arrange
    let mut history = history_of(&[place_in("A.cs", 0, 0), place_in("B.cs", 0, 0)]);

    // Act
    let reached = history.navigate_backward(Some(place_in("C.cs", 9, 0)));

    // Assert
    assert_eq!(reached, Some(place_in("A.cs", 0, 0)));
    assert_eq!(history.places(), [place_in("A.cs", 0, 0), place_in("B.cs", 0, 0)]);
}

#[test]
fn map_through_edit_when_the_current_place_was_updated_should_move_it_from_where_it_is_now() {
    // Arrange
    let mut history = history_of(&[place_in("A.cs", 0, 0), place_in("B.cs", 0, 0)]);
    history.navigate_backward(Some(place_in("B.cs", 0, 0)));
    history.update_current(place_in("A.cs", 30, 0));

    // Act
    history.map_through_edit(Path::new("A.cs"), TextPosition::default()..TextPosition::default(), TextPosition::new(LineIndex::new(2), ByteOffset::new(0)));

    // Assert
    assert_eq!(history.places(), [place_in("A.cs", 32, 0), place_in("B.cs", 0, 0)]);
}

#[test]
fn map_through_edit_when_a_document_was_renamed_onto_another_should_move_the_places_of_both() {
    // Arrange
    let mut history = history_of(&[place_in("A.cs", 0, 0), place_in("B.cs", 0, 0), place_in("A.cs", 40, 0)]);
    history.rename_document(Path::new("A.cs"), Path::new("B.cs"));

    // Act
    history.map_through_edit(Path::new("B.cs"), TextPosition::default()..TextPosition::default(), TextPosition::new(LineIndex::new(1), ByteOffset::new(0)));

    // Assert
    assert_eq!(history.places(), [place_in("B.cs", 1, 0), place_in("B.cs", 1, 0), place_in("B.cs", 41, 0)]);
}

#[test]
fn rename_document_when_the_path_is_unchanged_or_has_no_places_should_change_nothing() {
    // Arrange
    let places = [place_in("A.cs", 0, 0), place_in("B.cs", 0, 0)];
    let cases = [("the same path", "A.cs", "A.cs"), ("a document with no places", "C.cs", "D.cs")];

    for (case, from, to) in cases {
        let mut history = history_of(&places);

        // Act
        history.rename_document(Path::new(from), Path::new(to));

        // Assert
        assert_eq!(history.places(), places, "case: {case}");
    }
}

#[test]
fn remove_document_when_its_places_were_dropped_by_a_jump_should_change_nothing() {
    // Arrange
    let mut history = history_of(&[place_in("A.cs", 0, 0), place_in("B.cs", 0, 0)]);
    history.navigate_backward(None);
    history.record_jump(None, place_in("C.cs", 0, 0));

    // Act
    history.remove_document(Path::new("B.cs"));

    // Assert
    assert_eq!(history.places(), [place_in("A.cs", 0, 0), place_in("C.cs", 0, 0)]);
}
