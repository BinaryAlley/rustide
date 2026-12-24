//! Unit tests for [`DetailsSelection`] and [`ShownTexts`].

use rustide_user_interface::LineSelection;

use super::{DetailsSelection, ShownTexts};
use crate::detail_line::{DetailLine, DetailTextKind};

/// Returns the texts of a line with a label and a name, an empty line and one with a letter of two bytes, for the row with the key `row`.
fn shown_texts(row: u64) -> ShownTexts {
    let lines = [
        DetailLine::row(Some("file"), [("Source:".into(), DetailTextKind::Plain), ("Score.cs".into(), DetailTextKind::SourceLink)]),
        DetailLine::text("".into(), DetailTextKind::Code),
        DetailLine::text("caf\u{e9} 7".into(), DetailTextKind::Code),
    ];
    ShownTexts::new(Some(row), &lines)
}

/// Covers TESTEXP-050: texts of one line are copied with a space between them, and lines with a line break, empty ones too.
#[test]
fn selected_when_texts_of_several_lines_are_selected_should_join_them_as_they_are_drawn() {
    // Arrange
    let shown = shown_texts(1);
    let cases = [
        ((0, 3), (3, 5), Some("rce: Score.cs\n\ncaf\u{e9}")),
        ((3, 5), (0, 3), Some("rce: Score.cs\n\ncaf\u{e9}")),
        ((1, 0), (1, 5), Some("Score")),
        ((1, 2), (1, 2), None),
    ];
    for (anchor, head, expected) in cases {
        // Act
        let selected = shown.selected(LineSelection { anchor, head });

        // Assert
        assert_eq!(selected.as_deref(), expected, "{anchor:?} to {head:?}");
    }
}

/// Covers TESTEXP-050: a selection belongs to the texts it was made in, also when another row has the same ones.
#[test]
fn keep_only_for_when_another_row_is_shown_should_select_nothing() {
    // Arrange
    let mut selection = DetailsSelection::default();
    let is_selected = selection.select_all(shown_texts(1));
    let whole = selection.text(&shown_texts(1));
    let of_another_row = selection.text(&shown_texts(2));

    // Act
    selection.keep_only_for(&shown_texts(1));
    let kept = selection.text(&shown_texts(1));
    selection.keep_only_for(&shown_texts(2));

    // Assert
    assert!(is_selected && selection.is_empty());
    assert_eq!(whole.as_deref(), Some("Source: Score.cs\n\ncaf\u{e9} 7"));
    assert_eq!((of_another_row, kept, selection.text(&shown_texts(1))), (None, whole, None));
}

#[test]
fn select_all_when_there_is_no_text_should_return_false() {
    // Arrange
    let mut selection = DetailsSelection::default();

    // Act
    let is_selected = selection.select_all(ShownTexts::new(None, &[]));

    // Assert
    assert!(!is_selected && selection.is_empty());
}
