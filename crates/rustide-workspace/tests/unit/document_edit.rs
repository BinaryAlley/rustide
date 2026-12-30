//! Unit tests for [`DocumentEdit`].

use std::{ops::Range, path::PathBuf, sync::Arc};

use proptest::{collection, prelude::*};
use rustide_text::{ByteOffset, TextBuffer, TextEdit, TextSnapshot, TextVersion};

use crate::{
    Breakpoint, SourcePosition,
    document_edit::{DocumentEdit, EditedPlace, EditedPlaces, MANY_PLACES, ManyPlaces},
};

/// Returns the position in `line` at `column`, both counted from 1.
const fn at(line: u32, column: u32) -> SourcePosition {
    SourcePosition { line, column: Some(column) }
}

/// Returns a buffer in which `edits` were made of `text` at once, and the edit that this is.
fn edited(text: &str, edits: &[(Range<usize>, &str)]) -> (TextBuffer, DocumentEdit) {
    let mut buffer = TextBuffer::new(text);
    let before = buffer.snapshot();
    let edits: Vec<TextEdit> = edits.iter().map(|(range, new)| TextEdit::new(ByteOffset::new(range.start)..ByteOffset::new(range.end), *new)).collect();
    let after = buffer.apply(&edits).expect("the edits are in order and in the text");
    let changes = buffer.changed_places_since(before.version()).expect("the version is known").expect("there were edits");
    let edit = DocumentEdit::new(&before, &after, changes);
    (buffer, edit)
}

/// Covers ERRORLIST-033: what lies between the places of an edit moves as the text there does.
#[test]
fn map_when_three_places_were_edited_should_move_what_is_between_them_with_its_text() {
    // Arrange: a line above, a part of line 2 that gets longer, and two lines that go.
    let (_, edit) = edited("one\ntwo two\nthree\nfour\nfive\nsix\n", &[(0..0, "new\n"), (4..7, "second"), (18..28, "")]);
    let cases = [
        ("the first line", at(1, 1), at(2, 1)),
        ("in the text that got longer", at(2, 2), at(3, 1)),
        ("behind it in its line", at(2, 5), at(3, 8)),
        ("between the last two", at(3, 2), at(4, 2)),
        ("a line without a column", SourcePosition { line: 3, column: None }, SourcePosition { line: 4, column: None }),
        ("in the lines that went", at(5, 3), at(5, 1)),
        ("behind all", at(6, 2), at(5, 2)),
    ];

    for (case, position, expected) in cases {
        // Act
        let mapped = edit.map(position);

        // Assert
        assert_eq!(mapped, expected, "{case}");
    }
}

#[test]
fn opposite_when_the_edit_is_undone_should_be_the_edit_that_undoing_is() {
    // Arrange
    let (_, edit) = edited("one\ntwo\nthree\n", &[(0..3, "1"), (8..8, "new\n")]);
    let (_, undoing) = edited("1\ntwo\nnew\nthree\n", &[(0..1, "one"), (6..10, "")]);

    // Act
    let opposite = edit.opposite();

    // Assert
    assert_eq!(opposite, undoing);
    assert_ne!(opposite, edit);
    assert_eq!(opposite.map(edit.map(at(2, 2))), at(2, 2));
}

/// Covers AGENTS.md rule 24: Replace All makes one edit, however many places it changes, whose places are looked up when they are asked for.
#[test]
fn new_when_there_are_very_many_places_should_not_look_them_up_and_move_everything_all_the_same() {
    // Arrange
    let line_count = MANY_PLACES * 4;
    let text = "an old word\n".repeat(line_count);
    let edits: Vec<(Range<usize>, &str)> = (0..line_count).map(|line| (line * 12 + 3..line * 12 + 6, "newer")).collect();

    // Act
    let (_, edit) = edited(&text, &edits);

    // Assert
    assert!(matches!(edit.places, EditedPlaces::Many(_)));
    let last = u32::try_from(line_count).expect("there are few lines");
    for line in [1, 2, last / 2, last] {
        assert_eq!(edit.map(at(line, 2)), at(line, 2), "before the word in line {line}");
        assert_eq!(edit.map(at(line, 8)), at(line, 10), "behind the word in line {line}");
        assert_eq!(edit.opposite().map(at(line, 10)), at(line, 8), "undone in line {line}");
        assert_eq!(edit.place_deleting(at(line, 5)), Some(EditedPlace { replaced: at(line, 4)..at(line, 7), new: at(line, 4)..at(line, 9) }));
    }
}

/// Covers BREAKPOINT-018: a range follows the places that touch it by themselves, the last one first, and all before it as one.
#[test]
fn places_around_when_places_are_before_in_and_behind_the_range_should_return_those_that_matter() {
    // Arrange
    let (_, edit) = edited("a b c d e\n", &[(0..0, "x"), (2..3, "bb"), (4..5, "cc"), (6..7, "dd"), (8..9, "ee")]);

    // Act
    let around: Vec<EditedPlace> = edit.places_around(&(at(1, 5)..at(1, 7))).collect();

    // Assert
    let place = |start, old_end, new_end| EditedPlace { replaced: at(1, start)..at(1, old_end), new: at(1, start)..at(1, new_end) };
    assert_eq!(around, [place(7, 8, 9), place(5, 6, 7), place(1, 4, 6)]);
}

/// Covers BREAKPOINT-018: a statement that begins with its line, without a column, moves behind the line above when the break between them goes, and there it
/// follows the other places of that line.
#[test]
fn places_around_when_the_line_break_above_a_statement_without_a_column_goes_should_follow_the_other_places_of_the_line_above() {
    // Arrange
    let (_, edit) = edited("one\ntwo\n", &[(0..0, "new\n"), (1..1, "x"), (3..4, "")]);
    let breakpoint = Breakpoint::new(PathBuf::from("Cart.cs"), SourcePosition { line: 2, column: None }..at(2, 4));

    // Act
    let followed = breakpoint.statement_after(&edit);

    // Assert
    assert_eq!(followed, Some(at(2, 5)..at(2, 8)));
}

#[test]
fn map_when_nothing_was_changed_should_leave_the_position() {
    // Arrange
    let nothing: DocumentEdit = [].into_iter().collect();

    // Act
    let mapped = nothing.map(at(3, 4));

    // Assert
    assert_eq!((mapped, nothing.start(), nothing.place_deleting(at(3, 4))), (at(3, 4), None, None));
    assert_eq!(nothing.places_around(&(at(1, 1)..at(9, 1))).count(), 0);
}

/// Returns a strategy for a text and edits of it, in order: ranges between its characters and what takes their place.
fn text_with_edits() -> impl Strategy<Value = (String, Vec<(Range<usize>, String)>)> {
    ("[ab\né𝄞]{0,40}", collection::vec((0..=40_usize, 0..=40_usize, "[x\n𝄞]{0,3}"), 1..=5)).prop_map(|(text, wanted)| {
        let boundaries: Vec<usize> = text.char_indices().map(|(index, _)| index).chain([text.len()]).collect();
        let mut ends: Vec<usize> =
            wanted.iter().flat_map(|(first, second, _)| [boundaries[first % boundaries.len()], boundaries[second % boundaries.len()]]).collect();
        ends.sort_unstable();
        let edits = ends.chunks(2).zip(wanted).map(|(pair, (_, _, new))| (pair[0]..pair[1], new)).collect();
        (text, edits)
    })
}

proptest! {
    #[test]
    fn map_when_places_were_edited_should_follow_the_text((text, edits) in text_with_edits()) {
        // Arrange
        let edits: Vec<(Range<usize>, &str)> = edits.iter().map(|(range, new)| (range.clone(), new.as_str())).collect();
        let (buffer, few) = edited(&text, &edits);
        let (before, after) = (TextSnapshot::new(&text, TextVersion::default()), buffer.snapshot());
        let changes = buffer.changed_places_since(before.version()).expect("the version is known").expect("there were edits");
        let places = changes.places;
        let many = DocumentEdit {
            places: EditedPlaces::Many(ManyPlaces { before: before.clone(), after: after.clone(), places: Arc::clone(&places), is_opposite: false }),
        };

        for offset in text.char_indices().map(|(index, _)| index).chain([text.len()]).map(ByteOffset::new) {
            // Act
            let mapped = few.map(SourcePosition::of(offset, &before));

            // Assert
            let replaced = places.iter().find(|place| place.old.start <= offset && offset < place.old.end);
            let moved = || {
                let last = places.iter().rfind(|place| place.old.end <= offset);
                last.map_or(offset, |place| ByteOffset::new(place.new.end.get() + offset.get() - place.old.end.get()))
            };
            let expected = replaced.map_or_else(moved, |place| place.new.start);
            prop_assert_eq!(mapped, SourcePosition::of(expected, &after), "offset {}", offset);
            prop_assert_eq!(many.map(SourcePosition::of(offset, &before)), mapped, "offset {} of many", offset);
        }
        prop_assert_eq!(&many, &few);
        prop_assert_eq!(many.opposite(), few.opposite());
    }
}

/// A text, edits of it, in order, and two positions, in order.
type EditsAndRange = (String, Vec<(Range<usize>, String)>, Range<SourcePosition>);

/// Returns a strategy for a text with line breaks of Windows and edits of it as [`text_with_edits`] has them, and for two positions in order, of which the
/// first may have no column and both may be behind the end of their line or of the text.
fn windows_text_with_edits_and_range() -> impl Strategy<Value = EditsAndRange> {
    let position = || (1..=12_u32, 1..=12_u32);
    (text_with_edits(), position(), position(), any::<bool>()).prop_map(|((text, edits), first, second, has_column)| {
        let breaks_before = |offset: usize| text.bytes().take(offset).filter(|byte| *byte == b'\n').count();
        let widened = |offset: usize| offset + breaks_before(offset);
        let edits = edits.into_iter().map(|(range, new)| (widened(range.start)..widened(range.end), new.replace('\n', "\r\n"))).collect();
        let [(line, column), (end_line, end_column)] = if first <= second { [first, second] } else { [second, first] };
        let start = SourcePosition { line, column: has_column.then_some(column) };
        (text.replace('\n', "\r\n"), edits, start..at(end_line, end_column.saturating_add(1)))
    })
}

proptest! {
    /// Covers BREAKPOINT-018 and ERRORLIST-033: an edit of several places does to a statement what the edits of each place do one after the other, from the last
    /// to the first, and very many places do the same as few, also taken back and for positions that the text does not have.
    #[test]
    fn places_around_when_places_were_edited_should_be_as_edits_one_after_the_other((text, edits, statement) in windows_text_with_edits_and_range()) {
        // Arrange
        let edits: Vec<(Range<usize>, &str)> = edits.iter().map(|(range, new)| (range.clone(), new.as_str())).collect();
        let (buffer, few) = edited(&text, &edits);
        let (before, after) = (TextSnapshot::new(&text, TextVersion::default()), buffer.snapshot());
        let changes = buffer.changed_places_since(before.version()).expect("the version is known").expect("there were edits");
        let places = changes.places;
        let many = DocumentEdit {
            places: EditedPlaces::Many(ManyPlaces { before, after: after.clone(), places: Arc::clone(&places), is_opposite: false }),
        };
        let new_text = after.to_text();
        let one_by_one = places.iter().rev().try_fold(statement.clone(), |moved, place| {
            let new = new_text.get(place.new.start.get()..place.new.end.get()).expect("the place is in the new text");
            let (_, single) = edited(&text, &[(place.old.start.get()..place.old.end.get(), new)]);
            Breakpoint::new(PathBuf::from("Cart.cs"), moved).statement_after(&single)
        });
        let statement_after = |edit: &DocumentEdit| Breakpoint::new(PathBuf::from("Cart.cs"), statement.clone()).statement_after(edit);

        // Act
        let followed = statement_after(&few);

        // Assert
        prop_assert_eq!(&followed, &one_by_one);
        prop_assert_eq!(statement_after(&many), followed);
        prop_assert_eq!(statement_after(&many.opposite()), statement_after(&few.opposite()));
        for position in [statement.start, statement.end] {
            prop_assert_eq!(many.map(position), few.map(position));
            prop_assert_eq!(many.place_deleting(position), few.place_deleting(position));
            prop_assert_eq!(many.opposite().map(position), few.opposite().map(position));
        }
    }
}
