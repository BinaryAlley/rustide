//! Unit tests for [`NavigationPlace`].

use std::path::PathBuf;

use rustide_text::{ByteOffset, LineIndex, TextPosition};

use crate::NavigationPlace;

/// Returns the place in the document at `path` at `line` and `column`, both counted from 0.
fn place_in(path: &str, line: usize, column: usize) -> NavigationPlace {
    NavigationPlace::Document { path: PathBuf::from(path), position: TextPosition::new(LineIndex::new(line), ByteOffset::new(column)) }
}

/// Returns the place of the tool window `tool_window` with `selected_item` selected.
fn tool_window(tool_window: &'static str, selected_item: &str) -> NavigationPlace {
    NavigationPlace::ToolWindow { tool_window, selected_item: Some(selected_item.to_owned()) }
}

#[test]
fn is_same_line_as_when_places_are_compared_should_hold_for_one_line_of_one_document_or_one_tool_window() {
    // Arrange
    let cases = [
        ("the same line, another column", place_in("A.cs", 3, 0), place_in("A.cs", 3, 9), true),
        ("the next line", place_in("A.cs", 3, 0), place_in("A.cs", 4, 0), false),
        ("another document", place_in("A.cs", 3, 0), place_in("B.cs", 3, 0), false),
        ("one tool window, other items", tool_window("explorer", "one"), tool_window("explorer", "two"), true),
        ("two tool windows", tool_window("explorer", "one"), tool_window("changes", "one"), false),
        ("a document and a tool window", place_in("A.cs", 3, 0), tool_window("explorer", "one"), false),
        ("a tool window and a document", tool_window("explorer", "one"), place_in("A.cs", 3, 0), false),
    ];

    for (case, first, second, expected) in cases {
        // Act
        let is_same = first.is_same_line_as(&second);

        // Assert
        assert_eq!(is_same, expected, "case: {case}");
    }
}

#[test]
fn is_in_same_container_as_when_places_are_compared_should_hold_for_one_document_or_one_tool_window() {
    // Arrange
    let cases = [
        ("far apart in one document", place_in("A.cs", 0, 0), place_in("A.cs", 900, 0), true),
        ("two documents", place_in("A.cs", 0, 0), place_in("B.cs", 0, 0), false),
        ("one tool window", tool_window("explorer", "one"), tool_window("explorer", "two"), true),
        ("two tool windows", tool_window("explorer", "one"), tool_window("changes", "one"), false),
        ("a document and a tool window", place_in("A.cs", 0, 0), tool_window("explorer", "one"), false),
        ("a tool window and a document", tool_window("explorer", "one"), place_in("A.cs", 0, 0), false),
    ];

    for (case, first, second, expected) in cases {
        // Act
        let is_same = first.is_in_same_container_as(&second);

        // Assert
        assert_eq!(is_same, expected, "case: {case}");
    }
}

#[test]
fn is_near_when_places_are_compared_should_hold_below_the_distance_in_one_document_or_in_one_tool_window() {
    // Arrange
    let cases = [
        ("one line short of the distance", place_in("A.cs", 20, 0), place_in("A.cs", 30, 0), true),
        ("at the distance", place_in("A.cs", 20, 0), place_in("A.cs", 31, 0), false),
        ("at the distance, upward", place_in("A.cs", 20, 0), place_in("A.cs", 9, 0), false),
        ("another document", place_in("A.cs", 20, 0), place_in("B.cs", 20, 0), false),
        ("one tool window", tool_window("explorer", "one"), tool_window("explorer", "two"), true),
        ("a document and a tool window", place_in("A.cs", 0, 0), tool_window("explorer", "one"), false),
        ("a tool window and a document", tool_window("explorer", "one"), place_in("A.cs", 0, 0), false),
    ];

    for (case, first, second, expected) in cases {
        // Act
        let is_near = first.is_near(&second, 11);

        // Assert
        assert_eq!(is_near, expected, "case: {case}");
    }
}

#[test]
fn row_text_when_the_place_is_inside_a_name_should_start_the_detail_at_the_start_of_the_name() {
    // Arrange
    let line_text = "    private readonly List<Order> _orders = new(); // été";
    let cases = [
        ("inside an ASCII name", 36, "Customer.cs: _orders = new(); // été"),
        ("at the start of a name", 33, "Customer.cs: _orders = new(); // été"),
        ("on white space before a name", 32, "Customer.cs: _orders = new(); // été"),
        ("inside a name with accented letters", line_text.len() - 2, "Customer.cs: été"),
    ];

    for (case, column, expected) in cases {
        let place = place_in("Customer.cs", 4, column);

        // Act
        let text = place.row_text("Customer.cs", line_text);

        // Assert
        assert_eq!(text, expected, "case: {case}");
    }
}
