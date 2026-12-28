//! Unit tests for [`TextBuffer`].

use proptest::{collection, prelude::*};

use crate::{
    Bias, ByteOffset, ChangedPlace, ChangedPlaces, LineIndex, TextBuffer, TextChange, TextEdit, TextError, TextSnapshot, TextVersion, compose_edits,
    side_mapping::Replacement,
};

#[test]
fn apply_when_edits_are_in_order_should_make_the_next_version_with_every_edit() {
    // Arrange
    let mut buffer = TextBuffer::new("hello world");
    let edits = [
        TextEdit::new(ByteOffset::new(0)..ByteOffset::new(5), "goodbye"),
        TextEdit::insert(ByteOffset::new(11), "!"),
        TextEdit::delete(ByteOffset::new(5)..ByteOffset::new(6)),
    ];
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| edit.range.start);

    // Act
    let snapshot = buffer.apply(&sorted).expect("the edits are valid");

    // Assert
    assert_eq!(snapshot.to_text(), "goodbyeworld!");
    assert_eq!(snapshot.version(), TextVersion::new(1));
    assert_eq!(buffer.version(), TextVersion::new(1));
}

#[test]
fn apply_when_there_are_no_edits_should_keep_the_version() {
    // Arrange
    let mut buffer = TextBuffer::new("text");

    // Act
    let snapshot = buffer.apply(&[]).expect("no edits are valid");

    // Assert
    assert_eq!(snapshot.version(), TextVersion::default());
}

#[test]
fn apply_when_edits_are_wrong_should_fail_and_leave_the_buffer_unchanged() {
    // Arrange
    let mut buffer = TextBuffer::new("a\u{e9}cdef");
    let cases = [
        (vec![TextEdit::insert(ByteOffset::new(2), "x")], TextError::NotCharacterBoundary { offset: ByteOffset::new(2) }),
        (vec![TextEdit::insert(ByteOffset::new(40), "x")], TextError::OutOfBounds { end: ByteOffset::new(40), length: ByteOffset::new(7) }),
        (
            vec![TextEdit::delete(ByteOffset::new(3)..ByteOffset::new(5)), TextEdit::delete(ByteOffset::new(4)..ByteOffset::new(6))],
            TextError::OverlappingEdits { offset: ByteOffset::new(4) },
        ),
        (
            vec![TextEdit::insert(ByteOffset::new(5), "x"), TextEdit::insert(ByteOffset::new(3), "y")],
            TextError::OverlappingEdits { offset: ByteOffset::new(3) },
        ),
    ];

    for (edits, expected) in cases {
        // Act
        let result = buffer.apply(&edits);

        // Assert
        assert_eq!(result, Err(expected));
        assert_eq!((buffer.version(), buffer.snapshot().to_text()), (TextVersion::default(), "a\u{e9}cdef".to_owned()));
    }
}

#[test]
fn map_offset_when_text_changed_around_it_should_follow_the_text() {
    // Arrange
    let mut buffer = TextBuffer::new("0123456789");
    let first = buffer.version();
    buffer.apply(&[TextEdit::insert(ByteOffset::new(2), "ab"), TextEdit::new(ByteOffset::new(5)..ByteOffset::new(7), "X")]).expect("valid edits");
    let second = buffer.version();
    buffer.apply(&[TextEdit::delete(ByteOffset::new(0)..ByteOffset::new(1))]).expect("a valid edit");
    let cases = [
        (first, 1, Bias::Left, 0),
        (first, 2, Bias::Left, 1),
        (first, 2, Bias::Right, 3),
        (first, 4, Bias::Right, 5),
        (first, 6, Bias::Left, 6),
        (first, 6, Bias::Right, 7),
        (first, 7, Bias::Left, 7),
        (first, 9, Bias::Left, 9),
        (second, 3, Bias::Left, 2),
        (buffer.version(), 4, Bias::Left, 4),
    ];

    for (version, offset, bias, expected) in cases {
        // Act
        let mapped = buffer.map_offset(ByteOffset::new(offset), version, bias);

        // Assert
        assert_eq!(mapped, Ok(ByteOffset::new(expected)), "offset {offset} at version {version} with {bias:?}");
    }
}

#[test]
fn map_offset_when_the_version_is_newer_than_the_buffer_should_fail() {
    // Arrange
    let buffer = TextBuffer::new("text");

    // Act
    let mapped = buffer.map_offset(ByteOffset::new(1), TextVersion::new(5), Bias::Left);

    // Assert
    assert_eq!(mapped, Err(TextError::UnknownVersion { version: TextVersion::new(5), current: TextVersion::default() }));
}

#[test]
fn changed_since_when_nothing_changed_should_return_none() {
    // Arrange
    let mut buffer = TextBuffer::new("0123456789");
    buffer.apply(&[TextEdit::insert(ByteOffset::new(3), "ab")]).expect("a valid edit");
    buffer.apply(&[]).expect("no edits are valid");

    // Act
    let change = buffer.changed_since(buffer.version());

    // Assert
    assert_eq!(change, Ok(None));
}

#[test]
fn changed_since_when_the_version_is_newer_than_the_buffer_should_fail() {
    // Arrange
    let buffer = TextBuffer::new("text");

    // Act
    let change = buffer.changed_since(TextVersion::new(3));

    // Assert
    assert_eq!(change, Err(TextError::UnknownVersion { version: TextVersion::new(3), current: TextVersion::default() }));
}

#[test]
fn changed_since_when_one_edit_was_made_should_return_exactly_that_edit() {
    // Arrange
    let cases = [
        ("insertion inside the text", TextEdit::insert(ByteOffset::new(4), "ab"), (4, 4, 6)),
        ("insertion at the start", TextEdit::insert(ByteOffset::new(0), "s"), (0, 0, 1)),
        ("insertion at the end", TextEdit::insert(ByteOffset::new(10), "e"), (10, 10, 11)),
        ("deletion inside the text", TextEdit::delete(ByteOffset::new(2)..ByteOffset::new(5)), (2, 5, 2)),
        ("deletion at the start", TextEdit::delete(ByteOffset::new(0)..ByteOffset::new(2)), (0, 2, 0)),
        ("deletion at the end", TextEdit::delete(ByteOffset::new(8)..ByteOffset::new(10)), (8, 10, 8)),
        ("deletion of the whole text", TextEdit::delete(ByteOffset::new(0)..ByteOffset::new(10)), (0, 10, 0)),
        ("replacement", TextEdit::new(ByteOffset::new(3)..ByteOffset::new(6), "\u{e9}"), (3, 6, 5)),
    ];

    for (case, edit, (start, old_end, new_end)) in cases {
        let mut buffer = TextBuffer::new("0123456789");
        let before = buffer.version();
        buffer.apply(&[edit]).expect("the edit is valid");

        // Act
        let change = buffer.changed_since(before);

        // Assert
        let expected = TextChange { start: ByteOffset::new(start), old_end: ByteOffset::new(old_end), new_end: ByteOffset::new(new_end) };
        assert_eq!(change, Ok(Some(expected)), "case: {case}");
    }
}

#[test]
fn changed_since_when_one_version_has_several_edits_should_span_from_the_first_to_the_last() {
    // Arrange
    let mut buffer = TextBuffer::new("0123456789");
    let before = buffer.version();
    buffer.apply(&[TextEdit::insert(ByteOffset::new(1), "ab"), TextEdit::delete(ByteOffset::new(6)..ByteOffset::new(8))]).expect("valid edits");

    // Act
    let change = buffer.changed_since(before);

    // Assert
    assert_eq!(buffer.snapshot().to_text(), "0ab1234589");
    assert_eq!(change, Ok(Some(TextChange { start: ByteOffset::new(1), old_end: ByteOffset::new(8), new_end: ByteOffset::new(8) })));
}

#[test]
fn changed_since_when_several_versions_were_made_should_span_the_changes_of_every_one() {
    // Arrange
    let mut buffer = TextBuffer::new("0123456789");
    let first = buffer.version();
    buffer.apply(&[TextEdit::insert(ByteOffset::new(7), "xy")]).expect("a valid edit");
    let second = buffer.version();
    buffer.apply(&[TextEdit::delete(ByteOffset::new(1)..ByteOffset::new(3))]).expect("a valid edit");

    // Act
    let since_first = buffer.changed_since(first);
    let since_second = buffer.changed_since(second);

    // Assert
    assert_eq!(buffer.snapshot().to_text(), "03456xy789");
    assert_eq!(since_first, Ok(Some(TextChange { start: ByteOffset::new(1), old_end: ByteOffset::new(7), new_end: ByteOffset::new(7) })));
    assert_eq!(since_second, Ok(Some(TextChange { start: ByteOffset::new(1), old_end: ByteOffset::new(3), new_end: ByteOffset::new(1) })));
}

#[test]
fn changed_since_when_versions_edited_both_ends_should_span_the_whole_text() {
    // Arrange
    let mut buffer = TextBuffer::new("0123456789");
    let before = buffer.version();
    buffer.apply(&[TextEdit::delete(ByteOffset::new(0)..ByteOffset::new(1))]).expect("a valid edit");
    buffer.apply(&[TextEdit::insert(ByteOffset::new(9), "z")]).expect("a valid edit");

    // Act
    let change = buffer.changed_since(before);

    // Assert
    assert_eq!(buffer.snapshot().to_text(), "123456789z");
    assert_eq!(change, Ok(Some(TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(10), new_end: ByteOffset::new(10) })));
}

#[test]
fn changed_places_since_when_versions_changed_places_apart_should_return_each_and_the_range_of_all() {
    // Arrange
    let mut buffer = TextBuffer::new("0123456789");
    let before = buffer.version();
    buffer.apply(&[TextEdit::insert(ByteOffset::new(1), "ab"), TextEdit::delete(ByteOffset::new(6)..ByteOffset::new(8))]).expect("valid edits");
    buffer.apply(&[TextEdit::insert(ByteOffset::new(3), "c")]).expect("a valid edit");
    let range = |start, end| ByteOffset::new(start)..ByteOffset::new(end);

    // Act
    let changes = buffer.changed_places_since(before).expect("the version is known");

    // Assert
    assert_eq!(buffer.snapshot().to_text(), "0abc1234589");
    let places = [ChangedPlace { old: range(1, 1), new: range(1, 4) }, ChangedPlace { old: range(6, 8), new: range(9, 9) }];
    let whole = TextChange { start: ByteOffset::new(1), old_end: ByteOffset::new(8), new_end: ByteOffset::new(9) };
    assert_eq!(changes, Some(ChangedPlaces { whole, places: places.into() }));
    assert_eq!(buffer.changed_places_since(buffer.version()), Ok(None));
}

#[test]
fn changed_places_since_when_a_change_was_taken_back_should_return_no_place_and_still_the_range() {
    // Arrange
    let mut buffer = TextBuffer::new("0123");
    let before = buffer.version();
    buffer.apply(&[TextEdit::insert(ByteOffset::new(2), "ab")]).expect("a valid edit");
    buffer.apply(&[TextEdit::delete(ByteOffset::new(2)..ByteOffset::new(4))]).expect("a valid edit");

    // Act
    let changes = buffer.changed_places_since(before);

    // Assert
    assert_eq!(changes.map(|known| known.map(|found| found.places.len())), Ok(Some(0)));
}

#[test]
fn changed_places_since_when_the_version_is_newer_than_the_buffer_should_fail() {
    // Arrange
    let buffer = TextBuffer::new("text");

    // Act
    let changes = buffer.changed_places_since(TextVersion::new(3));

    // Assert
    assert_eq!(changes, Err(TextError::UnknownVersion { version: TextVersion::new(3), current: TextVersion::default() }));
}

#[test]
fn edits_since_when_nothing_changed_should_return_no_edits() {
    // Arrange
    let mut buffer = TextBuffer::new("0123456789");
    buffer.apply(&[TextEdit::insert(ByteOffset::new(3), "ab")]).expect("a valid edit");

    // Act
    let edits = buffer.edits_since(buffer.version());

    // Assert
    assert_eq!(edits, Ok(Vec::new()));
}

#[test]
fn places_since_when_the_version_is_newer_than_the_buffer_should_fail() {
    // Arrange
    let buffer = TextBuffer::new("text");

    // Act
    let places = buffer.places_since(TextVersion::new(3));

    // Assert
    assert_eq!(places, Err(TextError::UnknownVersion { version: TextVersion::new(3), current: TextVersion::default() }));
}

#[test]
fn edits_since_when_the_version_is_newer_than_the_buffer_should_fail() {
    // Arrange
    let buffer = TextBuffer::new("text");

    // Act
    let edits = buffer.edits_since(TextVersion::new(3));

    // Assert
    assert_eq!(edits, Err(TextError::UnknownVersion { version: TextVersion::new(3), current: TextVersion::default() }));
}

#[test]
fn edits_since_when_one_version_edited_places_far_apart_should_return_each_edit_by_itself() {
    // Arrange
    let mut buffer = TextBuffer::new("0123456789");
    let before = buffer.version();
    let made = [
        TextEdit::insert(ByteOffset::new(0), "s"),
        TextEdit::new(ByteOffset::new(4)..ByteOffset::new(6), "\u{e9}"),
        TextEdit::delete(ByteOffset::new(9)..ByteOffset::new(10)),
    ];
    buffer.apply(&made).expect("valid edits");

    // Act
    let edits = buffer.edits_since(before);

    // Assert
    assert_eq!(buffer.snapshot().to_text(), "s0123\u{e9}678");
    assert_eq!(edits, Ok(made.to_vec()), "what is between the edits is in none of them");
}

#[test]
fn edits_since_when_several_versions_were_made_should_return_what_they_do_together_to_the_earlier_text() {
    // Arrange
    let at = ByteOffset::new;
    let mut buffer = TextBuffer::new("0123456789");
    let first = buffer.version();
    buffer.apply(&[TextEdit::insert(at(7), "xy")]).expect("a valid edit");
    let second = buffer.version();
    buffer.apply(&[TextEdit::delete(at(1)..at(3))]).expect("a valid edit");

    // Act
    let since_first = buffer.edits_since(first);
    let since_second = buffer.edits_since(second);

    // Assert
    assert_eq!(buffer.snapshot().to_text(), "03456xy789");
    assert_eq!(since_first, Ok(vec![TextEdit::delete(at(1)..at(3)), TextEdit::insert(at(7), "xy")]), "the ranges are in the text at the first version");
    assert_eq!(since_second, Ok(vec![TextEdit::delete(at(1)..at(3))]));
}

#[test]
fn edits_since_when_versions_changed_the_same_place_should_return_one_edit_with_the_text_as_it_is_now() {
    // Arrange
    let at = ByteOffset::new;
    let cases = [
        (
            "a run of typing",
            vec![TextEdit::insert(at(3), "a"), TextEdit::insert(at(4), "\u{e9}"), TextEdit::insert(at(6), "c")],
            vec![TextEdit::insert(at(3), "a\u{e9}c")],
        ),
        ("typing taken back", vec![TextEdit::insert(at(3), "ab"), TextEdit::delete(at(3)..at(5))], vec![]),
        ("a part of what was typed taken out", vec![TextEdit::insert(at(2), "abcd"), TextEdit::delete(at(3)..at(5))], vec![TextEdit::insert(at(2), "ad")]),
        ("backspace over older text", vec![TextEdit::insert(at(3), "a"), TextEdit::delete(at(1)..at(4))], vec![TextEdit::delete(at(1)..at(3))]),
    ];

    for (case, versions, expected) in cases {
        let mut buffer = TextBuffer::new("0123456789");
        let before = buffer.version();
        for edit in versions {
            buffer.apply(&[edit]).expect("the edit is valid");
        }

        // Act
        let edits = buffer.edits_since(before);

        // Assert
        assert_eq!(edits, Ok(expected), "case: {case}");
    }
}

#[test]
fn edits_since_when_the_buffer_was_made_of_a_snapshot_should_return_the_edits_made_to_that_snapshot() {
    // Arrange
    let snapshot = TextSnapshot::new("0123456789", TextVersion::new(7));
    let mut buffer = TextBuffer::from_snapshot(snapshot);
    buffer.apply(&[TextEdit::insert(ByteOffset::new(2), "ab")]).expect("a valid edit");

    // Act
    let edits = buffer.edits_since(TextVersion::new(7));

    // Assert
    assert_eq!(edits, Ok(vec![TextEdit::insert(ByteOffset::new(2), "ab")]));
}

/// Returns a strategy for a text and an edit of it whose range lies on character boundaries.
///
/// The boundaries are derived from the text, never filtered from arbitrary offsets, so every generated case is valid.
fn text_with_edit() -> impl Strategy<Value = (String, usize, usize, String)> {
    ("[a\u{e9}\u{4e2d}\\n\\r ]{0,40}", "[x\u{1d11e}\\n]{0,8}").prop_flat_map(|(text, replacement)| {
        let boundaries: Vec<usize> = text.char_indices().map(|(index, _)| index).chain([text.len()]).collect();
        let boundary_count = boundaries.len();
        (Just(text), Just(boundaries), 0..boundary_count, 0..boundary_count, Just(replacement)).prop_map(|(text, boundaries, first, second, replacement)| {
            let start = boundaries.get(first.min(second)).copied().unwrap_or_default();
            let end = boundaries.get(first.max(second)).copied().unwrap_or_default();
            (text, start, end, replacement)
        })
    })
}

/// Returns a strategy for a text, the edits of several versions of it and a seed for the version to compare with. Each
/// edit is a seed for where it starts, how many characters it removes and the text it inserts; the test snaps the seeds
/// to the character boundaries of the text the edit applies to, so every generated case is valid.
fn text_with_versions() -> impl Strategy<Value = (String, Vec<(usize, usize, String)>, usize)> {
    ("[a\u{e9}\u{4e2d}\\n ]{0,40}", collection::vec((0..=64_usize, 0..=4_usize, "[x\u{1d11e}\\n]{0,4}"), 1..=6), 0..=6_usize)
}

#[test]
fn display_when_units_are_formatted_should_show_their_numbers() {
    // Arrange
    let version = TextVersion::default().next();

    // Act
    let shown = (ByteOffset::new(12).to_string(), LineIndex::new(3).to_string(), version.to_string());

    // Assert
    assert_eq!(shown, ("12".to_owned(), "3".to_owned(), "1".to_owned()));
    assert_eq!(TextVersion::new(7).get(), 7);
}

proptest! {
    #[test]
    fn apply_when_an_edit_is_valid_should_match_replacing_in_a_string((text, start, end, replacement) in text_with_edit()) {
        // Arrange
        let mut buffer = TextBuffer::new(&text);
        let mut expected = text.clone();
        expected.replace_range(start..end, &replacement);

        // Act
        let snapshot = buffer.apply(&[TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), replacement.clone())]).expect("the strategy only produces valid edits");

        // Assert
        prop_assert_eq!(snapshot.to_text(), expected);
        prop_assert_eq!(buffer.map_offset(ByteOffset::new(start), TextVersion::default(), Bias::Left), Ok(ByteOffset::new(start)));
        prop_assert_eq!(buffer.map_offset(ByteOffset::new(text.len()), TextVersion::default(), Bias::Right), Ok(ByteOffset::new(text.len() - (end - start) + replacement.len())));
    }

    #[test]
    fn changed_since_when_versions_were_edited_should_cover_every_change((text, versions, from_seed) in text_with_versions()) {
        // Arrange
        let mut buffer = TextBuffer::new(&text);
        let mut texts = vec![text];
        for (position_seed, removed_characters, inserted) in versions {
            let current = buffer.snapshot().to_text();
            let boundaries: Vec<usize> = current.char_indices().map(|(index, _)| index).chain([current.len()]).collect();
            let start_index = position_seed % boundaries.len();
            let end_index = (start_index + removed_characters).min(boundaries.len() - 1);
            let start = boundaries.get(start_index).copied().unwrap_or_default();
            let end = boundaries.get(end_index).copied().unwrap_or_default();
            buffer.apply(&[TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), inserted)]).expect("the seeds are snapped to character boundaries");
            texts.push(buffer.snapshot().to_text());
        }
        let from_index = from_seed % texts.len();
        let from = TextVersion::new(u64::try_from(from_index).expect("a handful of versions fits in 64 bits"));
        let earlier = texts.get(from_index).cloned().unwrap_or_default();
        let later = buffer.snapshot().to_text();

        // Act
        let change = buffer.changed_since(from);

        // Assert
        match change {
            Ok(None) => prop_assert_eq!(&earlier, &later, "nothing changed, so the texts must be the same"),
            Ok(Some(change)) => {
                let (start, old_end, new_end) = (change.start.get(), change.old_end.get(), change.new_end.get());
                prop_assert!(start <= old_end && start <= new_end, "the range is ordered: {:?}", change);
                prop_assert!(old_end <= earlier.len() && new_end <= later.len(), "the range is inside both texts: {:?}", change);
                prop_assert_eq!(earlier.as_bytes().get(..start), later.as_bytes().get(..start), "the text before the range is the same");
                prop_assert_eq!(earlier.as_bytes().get(old_end..), later.as_bytes().get(new_end..), "the text after the range is the same");
            }
            Err(error) => prop_assert!(false, "the version is known to the buffer: {}", error),
        }
    }

    #[test]
    fn edits_since_when_versions_were_edited_should_return_what_composing_their_edits_returns(
        text in "[a-e\u{e9}\n]{0,30}",
        changes in collection::vec(collection::vec((0_usize..=1000, 0_usize..=1000, "[v-z\u{e8}\n]{0,4}"), 1..4), 1..8),
        from_seed in 0..=8_usize,
    ) {
        // Arrange
        let mut buffer = TextBuffer::new(&text);
        let mut texts = vec![text];
        let mut applied: Vec<Vec<TextEdit>> = Vec::new();
        for change in changes {
            let snapshot = buffer.snapshot();
            let place = |thousandths: usize| snapshot.floor_to_character(ByteOffset::new(snapshot.length().get() * thousandths / 1000));
            let mut ends: Vec<ByteOffset> = change.iter().flat_map(|(start, end, _)| [place(*start), place(*end)]).collect();
            ends.sort_unstable();
            let edits: Vec<TextEdit> =
                ends.as_chunks::<2>().0.iter().zip(&change).map(|([start, end], (_, _, new_text))| TextEdit::new(*start..*end, new_text.clone())).collect();
            buffer.apply(&edits).expect("the seeds are snapped to character boundaries, in order");
            texts.push(buffer.snapshot().to_text());
            applied.push(edits);
        }
        let from_index = from_seed % texts.len();
        let from = TextVersion::new(u64::try_from(from_index).expect("a handful of versions fits in 64 bits"));
        let earlier = texts.get(from_index).cloned().unwrap_or_default();
        let composed = compose_edits(applied.iter().skip(from_index).map(Vec::as_slice));

        // Act
        let edits = buffer.edits_since(from);

        // Assert
        prop_assert_eq!(&edits, &composed, "each place that changed is an edit by itself, as for the edits themselves");
        let places = buffer.places_since(from).expect("the version is known to the buffer");
        let mut growth = 0;
        let expected: Vec<_> = edits
            .iter()
            .flatten()
            .map(|edit| {
                let (old, new_start) = (edit.range.start.get()..edit.range.end.get(), edit.range.start.get().saturating_add_signed(growth));
                growth += edit.text.len().cast_signed() - old.len().cast_signed();
                Replacement { old, new: new_start..new_start + edit.text.len() }
            })
            .collect();
        prop_assert_eq!(places, expected, "the places are those of the edits");
        let made_again = TextBuffer::new(&earlier).apply(&edits.expect("the version is known to the buffer")).map(|snapshot| snapshot.to_text());
        prop_assert_eq!(made_again, Ok(buffer.snapshot().to_text()), "the edits make the earlier text into the current one");
    }
}

/// Covers AGENTS.md rule 25: what was found for a text that was there before the buffer's own is not taken for one of this text.
#[test]
fn check_known_when_the_version_is_older_than_the_first_one_should_refuse_it() {
    // Arrange
    let first = TextVersion::new(5);
    let mut buffer = TextBuffer::from_snapshot(TextSnapshot::new("abc", first));
    buffer.apply(&[TextEdit { range: ByteOffset::new(0)..ByteOffset::new(0), text: "x".to_owned() }]).expect("the edit is in the text");
    for (version, is_known) in [(TextVersion::new(4), false), (first, true), (first.next(), true), (first.next().next(), false)] {
        // Act
        let outcomes =
            [buffer.changed_since(version).is_ok(), buffer.edits_since(version).is_ok(), buffer.map_offset(ByteOffset::new(1), version, Bias::Left).is_ok()];

        // Assert
        assert_eq!(outcomes, [is_known; 3], "version: {version:?}");
    }
}
