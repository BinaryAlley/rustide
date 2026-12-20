//! Unit tests for how an area follows the edits of its text (QUICKFIND-034, QUICKFIND-038).

use std::ops::Range;

use rustide_editor::{EditorModel, EditorSettings};
use rustide_text::{ByteOffset, LineEnding, TextEdit};
use rustide_text_search::SearchedParts;

use super::{NextSteps, SearchedArea};

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Returns what Undo and Redo do next in `model`.
fn next_steps(model: &EditorModel) -> NextSteps {
    NextSteps { undo: model.undo_step_ids(0..1).first().copied(), redo: model.redo_step_ids(0..1).first().copied() }
}

/// Moves `area` to the text of `model` as it is now, and returns where it is.
fn moved(area: &mut SearchedArea, model: &EditorModel) -> Option<String> {
    let before = area.version();
    area.move_to(model.version(), next_steps(model), |place, bias| model.map_offset(place, before, bias).ok());
    area.parts().map(ToString::to_string)
}

/// The edits alone cannot say where an area was whose ends were replaced by nothing, so Undo and Redo of a replacement go by what was noted. Other steps
/// between them do not disturb that.
#[test]
fn move_to_when_a_replacement_is_undone_and_made_again_should_know_where_the_area_was() {
    // Arrange
    let mut model = EditorModel::new("cart 1 cart", LineEnding::LineFeed, EditorSettings::default());
    let mut area = SearchedArea::of_selection(1, SearchedParts::new([range(0, 11)]), model.version());
    let edits = vec![TextEdit::new(range(0, 4), String::new()), TextEdit::new(range(7, 11), String::new())];
    let step = model.change_text(edits, "Replace All").expect("the edits fit").expect("the text changes");
    area.note_replacement(step, SearchedParts::new([range(0, 3)]), model.version());
    model.change_text(vec![TextEdit::new(range(0, 0), "new ".to_owned())], "Typing").expect("the edit fits");
    let after_typing = moved(&mut area, &model);

    // Act
    let mut seen = Vec::new();
    for take_step in [EditorModel::undo_steps, EditorModel::undo_steps, EditorModel::redo_steps, EditorModel::redo_steps] {
        take_step(&mut model, 1).expect("the step can be taken");
        seen.push(moved(&mut area, &model));
    }

    // Assert
    assert_eq!(after_typing.as_deref(), Some("4-7"));
    let places: Vec<Option<&str>> = seen.iter().map(Option::as_deref).collect();
    assert_eq!(places, [Some("0-3"), Some("0-11"), Some("0-3"), Some("4-7")]);
}

/// An area is gone once all of its text is, or when nobody knows where it is, and not while the block is not known yet.
#[test]
fn is_gone_when_the_text_of_the_area_was_deleted_should_say_so() {
    // Arrange
    let mut model = EditorModel::new("one cart two", LineEnding::LineFeed, EditorSettings::default());
    let version = model.version();
    let mut area = SearchedArea::of_selection(1, SearchedParts::new([range(4, 8)]), version);
    let mut lost = area.clone();
    let mut unknown = SearchedArea::of_unknown_block(2, version);
    let before = area.is_gone();
    model.change_text(vec![TextEdit::new(range(2, 9), String::new())], "Delete").expect("the edit fits");

    // Act
    for moving in [&mut area, &mut unknown] {
        moved(moving, &model);
    }
    lost.move_to(model.version(), NextSteps::default(), |_, _| None);

    // Assert
    assert_eq!([before, area.is_gone(), lost.is_gone(), unknown.is_gone()], [false, true, true, false]);
    assert!(unknown.parts().is_none() && unknown.version() == model.version());
}
