//! Unit tests for [`DrawnNames`].

use std::sync::Arc;

use rustide_text::{ByteOffset, LineEnding, LineIndex};

use crate::{DrawnNames, EditorModel, EditorSettings, Movement, NamePlaces, Selection, SelectionMode};

/// Returns a model of `text` in which `name` is drawn in the place of every `ab`.
fn model_with(text: &str, name: &str) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let ranges = text.match_indices("ab").map(|(start, found)| ByteOffset::new(start)..ByteOffset::new(start + found.len())).collect();
    let places = NamePlaces::new(model.snapshot(), ranges, model.settings().column_layout()).expect("the places are in order");
    model.draw_names(Some(DrawnNames::new(Arc::new(places), name.into())));
    model
}

#[test]
fn visual_column_when_another_name_is_drawn_should_count_that() {
    let cases = [("longer", [0, 6, 6, 7, 13, 14]), ("", [0, 0, 0, 1, 1, 2]), ("é", [0, 1, 1, 2, 3, 4])];
    for (name, expected) in cases {
        // Arrange
        let model = model_with("ab ab.", name);

        // Act
        let columns = [0, 1, 2, 3, 5, 6].map(|offset| model.visual_column(ByteOffset::new(offset)));

        // Assert
        assert_eq!(columns, expected, "{name}");
    }
}

#[test]
fn offset_at_visual_column_when_another_name_is_drawn_should_go_to_the_nearer_end() {
    let cases: [(&str, &[(usize, usize)]); 2] = [("longer", &[(0, 0), (2, 0), (4, 2), (6, 2), (7, 3), (14, 6), (99, 6)]), ("", &[(0, 2), (1, 5), (2, 6)])];
    for (name, places) in cases {
        // Arrange
        let model = model_with("ab ab.", name);

        for (column, expected) in places {
            // Act
            let offset = model.offset_at_visual_column(LineIndex::new(0), *column);

            // Assert
            assert_eq!(offset.get(), *expected, "{name} at {column}");
        }
    }
}

#[test]
fn draw_names_when_the_name_is_long_should_widen_the_text_and_leave_it_as_it_is() {
    // Arrange
    let text = "ab ab.\nother";
    let plain = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());

    // Act
    let mut model = model_with(text, "a_long_name");

    // Assert
    assert_eq!(model.widest_columns(), 24);
    assert_eq!((model.version(), model.is_modified(), model.snapshot().length()), (plain.version(), false, plain.snapshot().length()));
    model.draw_names(None);
    assert_eq!(model.widest_columns(), plain.widest_columns());
    assert!(model.drawn_names().is_none());
}

#[test]
fn drawn_names_when_the_text_is_edited_should_be_gone() {
    // Arrange
    let mut model = model_with("ab ab.", "longer");

    // Act
    model.insert_text("x").expect("the caret is in the text");

    // Assert
    assert!(model.drawn_names().is_none());
    assert_eq!(model.visual_column(ByteOffset::new(3)), 3);
}

#[test]
fn move_caret_when_another_name_is_drawn_should_keep_the_column_that_is_seen() {
    // Arrange
    let mut model = model_with("ab x\n0123456789", "longer");
    model.set_selection(Selection::caret(ByteOffset::new(3)));

    // Act
    model.move_caret(Movement::Down, SelectionMode::Move);

    // Assert
    assert_eq!(model.selection().head.get(), 5 + 7);
}

#[test]
fn select_column_rectangle_when_another_name_is_drawn_should_take_what_is_seen_there() {
    // Arrange
    let mut model = model_with("ab x\n0123456789", "longer");

    // Act
    model.select_column_rectangle((LineIndex::new(0), 7), (LineIndex::new(1), 8));

    // Assert
    let ranges: Vec<(usize, usize)> = model.selections().all().map(|selection| (selection.start().get(), selection.end().get())).collect();
    assert_eq!(ranges, [(3, 4), (12, 13)]);
}
