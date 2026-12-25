//! Integration tests for selected text that is dropped at another place (specs/editor/text-drag.md).

use std::ops::Range;

use rustide_editor::{BraceStructureProvider, EditorError, EditorModel, EditorSettings, Selection, Selections, StructureProvider, TextTransfer};
use rustide_text::{ByteOffset, LineEnding, LineIndex};

/// A drop: what the case is called, the text, the selections as anchor and head, the place, what becomes of the text, the text afterwards, and the selection
/// afterwards.
type DropCase = (&'static str, &'static str, &'static [(usize, usize)], usize, TextTransfer, &'static str, (usize, usize));

/// Returns the place `offset`.
fn at(offset: usize) -> ByteOffset {
    ByteOffset::new(offset)
}

/// Returns a model of `text` with a selection from each anchor to each head in `selected`.
fn with_selections(text: &str, line_ending: LineEnding, selected: &[(usize, usize)]) -> EditorModel {
    let mut model = EditorModel::new(text, line_ending, EditorSettings::default());
    model.set_selections(&Selections::from_selections(selected.iter().map(|(anchor, head)| Selection::new(at(*anchor), at(*head))), 0));
    model
}

/// Returns every selection of `model` as its anchor and head.
fn selections_of(model: &EditorModel) -> Vec<(usize, usize)> {
    model.selections().all().map(|selection| (selection.anchor.get(), selection.head.get())).collect()
}

/// Drops the selected text of `model` at `place` in the same text.
///
/// # Errors
///
/// Returns why the text cannot be dropped there.
fn drop_selected(model: &mut EditorModel, place: usize, transfer: TextTransfer) -> Result<(), EditorError> {
    let (text, taken) = (model.copy().text, model.selected_ranges());
    let moved: &[Range<ByteOffset>] = match transfer {
        TextTransfer::Move => &taken,
        TextTransfer::Copy => &[],
    };
    model.drop_text(&text, moved, at(place), transfer)
}

/// Covers TEXTDRAG-020, TEXTDRAG-021 and TEXTDRAG-023: the text goes in as it is and is selected with the caret at its end; several pieces arrive as one text.
#[test]
fn drop_text_when_the_text_is_from_the_same_document_should_put_it_there_and_select_it() {
    let cases: [DropCase; 9] = [
        ("moved forward", "one two three", &[(0, 4)], 8, TextTransfer::Move, "two one three", (4, 8)),
        ("moved back", "one two three", &[(4, 8)], 0, TextTransfer::Move, "two one three", (0, 4)),
        ("selected from its end", "one two three", &[(8, 4)], 0, TextTransfer::Move, "two one three", (0, 4)),
        ("copied", "one two", &[(0, 3)], 7, TextTransfer::Copy, "one twoone", (7, 10)),
        ("copied to its edge", "ab", &[(0, 1)], 1, TextTransfer::Copy, "aab", (1, 2)),
        ("whole lines", "a\n  b\nc\n", &[(2, 6)], 0, TextTransfer::Move, "  b\na\nc\n", (0, 4)),
        ("several pieces", "ab cd ef", &[(0, 2), (3, 5)], 8, TextTransfer::Move, "  efab\ncd", (4, 9)),
        ("several pieces, to the edge of one", "ab cd ef", &[(0, 2), (3, 5)], 3, TextTransfer::Move, " ab\ncd ef", (1, 6)),
        ("several pieces, one of them empty", "ab cd ef", &[(0, 2), (4, 4)], 8, TextTransfer::Copy, "ab cd efab", (8, 10)),
    ];

    for (case, text, selected, place, transfer, expected, selection) in cases {
        // Arrange
        let mut model = with_selections(text, LineEnding::LineFeed, selected);

        // Act
        drop_selected(&mut model, place, transfer).expect("the text can be dropped there");

        // Assert
        assert_eq!(model.snapshot().to_text(), expected, "case: {case}");
        assert_eq!(selections_of(&model), [selection], "case: {case}");
    }
}

/// Covers TEXTDRAG-024: a drop is one step to undo with a name of its own, which brings the text and the selection back.
#[test]
fn drop_text_when_undone_should_bring_back_the_text_and_the_selection_in_one_step() {
    for (transfer, name) in [(TextTransfer::Move, "Move Selected Text"), (TextTransfer::Copy, "Copy Selected Text")] {
        // Arrange
        let mut model = with_selections("one two three", LineEnding::LineFeed, &[(0, 4)]);
        drop_selected(&mut model, 8, transfer).expect("the text can be dropped there");
        let (count, names) = (model.undo_step_count(), model.undo_step_names(0..1));

        // Act
        let is_undone = model.undo();

        // Assert
        assert_eq!((is_undone, count, names), (Ok(true), 1, vec![name]));
        assert_eq!((model.snapshot().to_text(), selections_of(&model)), ("one two three".to_owned(), vec![(0, 4)]), "{name}");
    }
}

/// Covers TEXTDRAG-020: the line breaks become those of the document that gets the text, and what is selected there is not replaced.
#[test]
fn drop_text_when_the_text_is_from_another_document_should_use_the_line_breaks_of_this_one() {
    // Arrange
    let mut model = with_selections("ab\r\ncd", LineEnding::CarriageReturnLineFeed, &[(4, 6)]);

    // Act
    let dropped = model.drop_text("x\ny", &[], at(1), TextTransfer::Copy);

    // Assert
    assert_eq!(dropped, Ok(()));
    assert_eq!(model.snapshot().to_text(), "ax\r\nyb\r\ncd");
    assert_eq!(selections_of(&model), [(1, 5)]);
}

/// Covers TEXTDRAG-041: a place that the text does not have, one inside a character and one inside the text that is moved are refused, and nothing changes.
#[test]
fn drop_text_when_the_place_is_none_should_change_nothing() {
    let taken = [at(3)..at(7)];
    for (case, place, moved) in [("past the end", 99, &[][..]), ("inside a character", 1, &[]), ("inside the moved text", 5, &taken)] {
        // Arrange
        let mut model = with_selections("é one two", LineEnding::LineFeed, &[(3, 7)]);

        // Act
        let dropped = model.drop_text("one ", moved, at(place), TextTransfer::Move);

        // Assert
        assert!(dropped.is_err(), "case: {case}");
        assert_eq!((model.snapshot().to_text().as_str(), model.can_undo()), ("é one two", false), "case: {case}");
        assert_eq!(selections_of(&model), [(3, 7)], "case: {case}");
    }
}

/// Covers TEXTDRAG-022: the edges of a single selection count as inside for a move only, and with several selections those of none do.
#[test]
fn is_in_selection_when_the_place_is_at_an_edge_should_depend_on_what_becomes_of_the_text() {
    let single: &[(usize, usize)] = &[(2, 5)];
    let several: &[(usize, usize)] = &[(2, 5), (6, 8)];
    let cases = [
        ("inside", single, 3, true, true),
        ("at the beginning", single, 2, true, false),
        ("at the end", single, 5, true, false),
        ("before", single, 1, false, false),
        ("behind", single, 6, false, false),
        ("inside one of several", several, 7, true, true),
        ("at the edge of one of several", several, 5, false, false),
        ("beside a caret", &[(4, 4)], 4, false, false),
    ];

    for (case, selected, place, is_for_move, is_for_copy) in cases {
        // Arrange
        let model = with_selections("0123456789", LineEnding::LineFeed, selected);

        // Act
        let is_inside = [TextTransfer::Move, TextTransfer::Copy].map(|transfer| model.is_in_selection(at(place), transfer));

        // Assert
        assert_eq!(is_inside, [is_for_move, is_for_copy], "case: {case}");
    }
}

/// Covers TEXTDRAG-023: of a rectangle, the pieces that have text are taken, line by line.
#[test]
fn selected_ranges_when_a_rectangle_is_selected_should_return_its_piece_of_each_line() {
    // Arrange
    let mut model = with_selections("abcdef\nab\n\nabcdef", LineEnding::LineFeed, &[(0, 0)]);
    model.select_column_rectangle((LineIndex::new(0), 1), (LineIndex::new(3), 4));

    // Act
    let ranges = model.selected_ranges();

    // Assert
    assert_eq!(ranges, [at(1)..at(4), at(8)..at(9), at(12)..at(15)]);
}

/// Covers TEXTDRAG-023 and TEXTDRAG-024: what was moved to another document goes out in one step, and carets are left where it was.
#[test]
fn remove_moved_text_when_several_pieces_are_selected_should_take_all_out_in_one_step() {
    // Arrange
    let mut model = with_selections("ab cd ef", LineEnding::LineFeed, &[(0, 2), (3, 5)]);

    // Act
    let removed = model.remove_moved_text();

    // Assert
    assert_eq!(removed, Ok(()));
    assert_eq!((model.snapshot().to_text(), selections_of(&model)), ("  ef".to_owned(), vec![(0, 0), (1, 1)]));
    assert_eq!((model.undo_step_count(), model.undo_step_names(0..1)), (1, vec!["Move Selected Text"]));
}

/// Covers TEXTDRAG-025: hidden text goes along and is expanded where it arrives, and a collapsed region that gets the text inside expands.
#[test]
fn drop_text_when_regions_are_collapsed_should_expand_what_it_touches() {
    let text = "a {\n  b\n}\nx\nc {\n  d\n}\n";
    for (case, selected, place, expected) in [
        ("the hidden text is moved", (0, 10), 22, "x\nc {\n  d\n}\na {\n  b\n}\n"),
        ("the text goes into hidden text", (10, 12), 6, "a {\n  x\nb\n}\nc {\n  d\n}\n"),
    ] {
        // Arrange
        let mut model = with_selections(text, LineEnding::LineFeed, &[selected]);
        let snapshot = model.snapshot();
        model.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
        assert!(model.toggle_outlining_at_line(LineIndex::new(0)), "case: {case}");
        model.set_selection(Selection::new(at(selected.0), at(selected.1)));

        // Act
        drop_selected(&mut model, place, TextTransfer::Move).expect("the text can be dropped there");

        // Assert
        assert_eq!(model.snapshot().to_text(), expected, "case: {case}");
        let display = model.outlining().display_map();
        assert_eq!(display.row_count(), model.snapshot().line_count(), "case: {case}");
    }
}

/// Covers TEXTDRAG-041: a place inside a character, of which a CRLF line break is one, is the one before it.
#[test]
fn place_to_drop_at_when_it_is_inside_a_character_should_be_before_that() {
    let cases = [
        ("before a line break", 3, 3),
        ("inside one", 4, 3),
        ("behind one", 5, 5),
        ("behind a lone line feed", 7, 7),
        ("inside a letter", 8, 7),
        ("at the end", 10, 10),
    ];
    for (case, offset, expected) in cases {
        // Arrange
        let model = with_selections("one\r\n\n\n\u{e9}\r", LineEnding::CarriageReturnLineFeed, &[(0, 0)]);

        // Act
        let place = model.place_to_drop_at(at(offset));

        // Assert
        assert_eq!(place, at(expected), "case: {case}");
    }
}
