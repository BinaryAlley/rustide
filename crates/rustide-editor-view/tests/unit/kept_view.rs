//! Unit tests for [`KeptView`].

use rustide_editor::{EditorModel, EditorSettings, Selection, ZoomLevel};
use rustide_text::{ByteOffset, LineEnding, TextVersion};

use crate::kept_view::KeptView;

/// Returns a model of `text` with line feeds and default settings.
fn model(text: &str) -> EditorModel {
    EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default())
}

/// Returns the selection from `anchor` to `head`.
fn selection(anchor: usize, head: usize) -> Selection {
    Selection::new(ByteOffset::new(anchor), ByteOffset::new(head))
}

/// Returns the selections of `model`, in the order of the text.
fn selections_of(model: &EditorModel) -> Vec<Selection> {
    model.selections().all().collect()
}

/// Covers SPLIT-022: what one view has in the model is kept while the model is another view's, and comes back with the next exchange.
#[test]
fn exchange_with_when_called_twice_should_give_the_model_the_carets_and_the_zoom_of_each_view_in_turn() {
    // Arrange
    let mut editor = model("one\ntwo\n");
    editor.set_selection(selection(0, 3));
    editor.add_selection(selection(4, 7));
    editor.set_zoom(ZoomLevel::NORMAL.zoomed_in());
    let mut kept = KeptView::at_start(editor.version(), ZoomLevel::NORMAL);

    // Act
    kept.exchange_with(&mut editor);
    let of_new_view = (selections_of(&editor), editor.zoom());
    kept.exchange_with(&mut editor);

    // Assert
    assert_eq!(of_new_view, (vec![selection(0, 0)], ZoomLevel::NORMAL), "a new view has one caret at the beginning and the zoom it was given");
    assert_eq!((selections_of(&editor), editor.zoom()), (vec![selection(0, 3), selection(4, 7)], ZoomLevel::NORMAL.zoomed_in()));
}

/// Covers PEEK-006: the carets and the zoom go into the model of another text, the carets at the same places as far as that text reaches.
#[test]
fn put_into_when_the_model_holds_another_text_should_put_the_carets_at_the_same_places_as_far_as_the_text_reaches() {
    // Arrange
    let mut before = model("one\ntw\u{f6}\nthree\n");
    before.set_selection(selection(0, 3));
    before.add_selection(selection(4, 8));
    before.add_selection(selection(9, 14));
    before.set_zoom(ZoomLevel::NORMAL.zoomed_in());
    let mut kept = KeptView::at_start(before.version(), ZoomLevel::NORMAL);
    kept.exchange_with(&mut before);
    let cases = [
        ("the same text", "one\ntw\u{f6}\nthree\n", vec![selection(0, 3), selection(4, 8), selection(9, 14)]),
        ("a text that ends inside a selection", "one\ntw\u{f6}\nth", vec![selection(0, 3), selection(4, 8), selection(9, 11)]),
        ("a text with a character across an end", "one\ntw\u{20ac}", vec![selection(0, 3), selection(4, 6), selection(9, 9)]),
        ("a text that ends before the last selection", "one\n", vec![selection(0, 3), selection(4, 4)]),
        ("an empty text", "", vec![selection(0, 0)]),
    ];

    for (case, text, selections) in cases {
        let mut editor = model(text);

        // Act
        kept.put_into(&mut editor);

        // Assert
        assert_eq!(selections_of(&editor), selections, "case: {case}");
        assert_eq!(editor.zoom(), ZoomLevel::NORMAL.zoomed_in(), "case: {case}");
    }
}

/// A view that was not used yet gives a model one caret at the beginning.
#[test]
fn put_into_when_the_view_is_new_should_put_one_caret_at_the_beginning() {
    // Arrange
    let kept = KeptView::at_start(TextVersion::default(), ZoomLevel::NORMAL.zoomed_in());
    let mut editor = model("one\ntwo\n");
    editor.set_selection(selection(4, 7));

    // Act
    kept.put_into(&mut editor);

    // Assert
    assert_eq!((selections_of(&editor), editor.zoom()), (vec![selection(0, 0)], ZoomLevel::NORMAL.zoomed_in()));
}
