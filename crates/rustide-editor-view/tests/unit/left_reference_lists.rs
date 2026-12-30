//! Unit tests for [`LeftReferenceLists`].

use rustide_editor::{EditorModel, EditorSettings, Selection};
use rustide_text::{ByteOffset, LineEnding};

use crate::left_reference_lists::{ChosenRow, LeftReferenceList, LeftReferenceLists};

/// Returns a list in which the file at `path` was folded and chosen.
fn left(path: &str) -> LeftReferenceList {
    LeftReferenceList { folded: vec![path.to_owned()], chosen: Some(ChosenRow::File(path.to_owned())) }
}

/// Covers REFHINT-064: what was left belongs to the member, which edits move, and a member has only what was left last.
#[test]
fn find_when_the_member_has_moved_should_return_what_was_left_last() {
    // Arrange
    let mut model = EditorModel::new("Fill Clear", LineEnding::LineFeed, EditorSettings::default());
    let mut lists = LeftReferenceLists::default();
    let (fill, clear) = (ByteOffset::new(0), ByteOffset::new(5));
    lists.keep((fill, model.version()), left("First.cs"), &model);
    lists.keep((clear, model.version()), left("Other.cs"), &model);
    lists.keep((fill, model.version()), left("Last.cs"), &model);
    model.set_selection(Selection::caret(ByteOffset::new(0)));
    model.insert_text("// ").expect("the text can be edited");

    // Act
    let found = [0, 3, 8].map(|offset| lists.find(ByteOffset::new(offset), &model).cloned());

    // Assert
    assert_eq!(found, [None, Some(left("Last.cs")), Some(left("Other.cs"))]);
}

/// Covers REFHINT-064: a list that was left with everything unfolded and nothing chosen takes back what was remembered before.
#[test]
fn keep_when_the_list_was_left_as_it_opens_should_forget_the_earlier_one() {
    // Arrange
    let model = EditorModel::new("Fill", LineEnding::LineFeed, EditorSettings::default());
    let mut lists = LeftReferenceLists::default();
    let name = (ByteOffset::new(0), model.version());
    lists.keep(name, left("First.cs"), &model);

    // Act
    lists.keep(name, LeftReferenceList::default(), &model);

    // Assert
    assert_eq!(lists.find(name.0, &model), None);
}
