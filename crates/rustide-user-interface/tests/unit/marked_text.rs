//! Unit tests for [`MarkedText`].

use std::sync::Arc;

use rustide_editor::{EditorModel, EditorSettings, Selection, TextMarks};
use rustide_text::{Bias, ByteOffset, LineEnding};

use super::MarkedText as _;

/// Covers AGENTS.md rule 25: the shorter way to find where offsets are now leads to the same places as going through all edits.
#[test]
fn map_from_when_the_text_was_edited_in_several_places_should_agree_with_the_model() {
    // Arrange
    let mut model = EditorModel::new("one two three four five", LineEnding::LineFeed, EditorSettings::default());
    let marks = TextMarks::new(Arc::from([]), model.version()).expect("nothing is out of order");
    let before = (0..=23).map(|offset| model.map_from(&marks)(ByteOffset::new(offset), Bias::Left).get()).collect::<Vec<_>>();
    let edits = [(8..13, "x"), (4..4, "new "), (4..6, ""), (12..12, "y")];

    // Act
    let outcomes = edits.map(|(place, text)| {
        model.set_selection(Selection::new(ByteOffset::new(place.start), ByteOffset::new(place.end)));
        if text.is_empty() { model.delete_forward() } else { model.insert_text(text) }
    });

    // Assert
    assert_eq!(before, (0..=23).collect::<Vec<_>>(), "nothing was edited");
    assert!(outcomes.iter().all(Result::is_ok), "{outcomes:?}");
    let map = model.map_from(&marks);
    for offset in (0..=23).map(ByteOffset::new) {
        for bias in [Bias::Left, Bias::Right] {
            assert_eq!(Ok(map(offset, bias)), model.map_offset(offset, marks.version(), bias), "{offset} to the {bias:?}");
        }
    }
}
