//! Unit tests for [`ClassificationMap`].

use std::{borrow::Cow, ops::Range, slice};

use proptest::{collection, prelude::*};
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, LineIndex, TextBuffer, TextEdit, TextSnapshot, TextVersion};

use crate::ClassificationMap;

/// The classification the tests give keywords.
const KEYWORD: Classification = Classification::new("keyword");

/// The classification the tests give comments.
const COMMENT: Classification = Classification::new("comment");

/// The classification the tests give names.
const VARIABLE: Classification = Classification::new("variable");

/// Returns the spans of each line of `snapshot`, as (start, end, classification name) counted from the line's start.
fn lines_of(map: &ClassificationMap, snapshot: &TextSnapshot) -> Vec<Vec<(usize, usize, &'static str)>> {
    (0..snapshot.line_count())
        .map(|line| {
            map.spans_on_line(LineIndex::new(line)).iter().map(|span| (span.range.start.get(), span.range.end.get(), span.classification.name())).collect()
        })
        .collect()
}

/// Returns the text each span of `snapshot` covers, with its line and classification name, in order.
fn texts_of(map: &ClassificationMap, snapshot: &TextSnapshot) -> Vec<(usize, String, &'static str)> {
    (0..snapshot.line_count())
        .flat_map(|line| {
            let line_text = snapshot.line_text(LineIndex::new(line)).map_or_else(String::new, Cow::into_owned);
            map.spans_on_line(LineIndex::new(line))
                .iter()
                .map(|span| {
                    (line, line_text.get(span.range.start.get()..span.range.end.get()).unwrap_or("<outside the line>").to_owned(), span.classification.name())
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn apply_update_when_the_map_is_empty_should_store_the_spans_by_line_from_the_line_start() {
    // Arrange
    let snapshot = TextSnapshot::new("int a;\nint b;\n", TextVersion::default());
    let update = ClassificationUpdate {
        range: ByteOffset::new(0)..snapshot.length(),
        spans: vec![
            ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(3), classification: KEYWORD },
            ClassifiedSpan { range: ByteOffset::new(7)..ByteOffset::new(10), classification: KEYWORD },
            ClassifiedSpan { range: ByteOffset::new(11)..ByteOffset::new(12), classification: VARIABLE },
        ],
    };
    let mut map = ClassificationMap::default();

    // Act
    map.apply_update(&update, &snapshot);

    // Assert
    assert_eq!(lines_of(&map, &snapshot), [vec![(0, 3, "keyword")], vec![(0, 3, "keyword"), (4, 5, "variable")], vec![]]);
}

#[test]
fn apply_update_when_the_range_covers_part_of_the_text_should_replace_the_spans_inside_it_only() {
    // Arrange
    let snapshot = TextSnapshot::new("int a;\nint b;\nint c;", TextVersion::default());
    let mut map = ClassificationMap::default();
    let keywords = [0, 7, 14].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD });
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..snapshot.length(), spans: keywords.to_vec() }, &snapshot);
    let update = ClassificationUpdate {
        range: ByteOffset::new(7)..ByteOffset::new(13),
        spans: vec![ClassifiedSpan { range: ByteOffset::new(11)..ByteOffset::new(12), classification: VARIABLE }],
    };

    // Act
    map.apply_update(&update, &snapshot);

    // Assert
    assert_eq!(lines_of(&map, &snapshot), [vec![(0, 3, "keyword")], vec![(4, 5, "variable")], vec![(0, 3, "keyword")]]);
}

#[test]
fn apply_update_when_the_range_cuts_a_span_should_keep_the_parts_outside_the_range() {
    // Arrange
    let snapshot = TextSnapshot::new("// a long comment", TextVersion::default());
    let mut map = ClassificationMap::default();
    let comment = ClassifiedSpan { range: ByteOffset::new(0)..snapshot.length(), classification: COMMENT };
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..snapshot.length(), spans: vec![comment] }, &snapshot);
    let update = ClassificationUpdate { range: ByteOffset::new(5)..ByteOffset::new(9), spans: Vec::new() };

    // Act
    map.apply_update(&update, &snapshot);

    // Assert
    assert_eq!(lines_of(&map, &snapshot), [vec![(0, 5, "comment"), (9, 17, "comment")]]);
}

#[test]
fn apply_update_when_a_span_runs_over_line_breaks_should_split_it_per_line_before_each_break() {
    // Arrange
    let text = "/* one\r\ntwo\nthree */ x";
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let comment_end = text.find(" x").expect("the text has a name after the comment");
    let update = ClassificationUpdate {
        range: ByteOffset::new(0)..snapshot.length(),
        spans: vec![ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(comment_end), classification: COMMENT }],
    };
    let mut map = ClassificationMap::default();

    // Act
    map.apply_update(&update, &snapshot);

    // Assert
    assert_eq!(lines_of(&map, &snapshot), [vec![(0, 6, "comment")], vec![(0, 3, "comment")], vec![(0, 8, "comment")]]);
}

#[test]
fn spans_on_line_when_the_line_is_past_the_last_should_return_no_span() {
    // Arrange
    let snapshot = TextSnapshot::new("int a;", TextVersion::default());
    let mut map = ClassificationMap::default();
    let keyword = ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(3), classification: KEYWORD };
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..snapshot.length(), spans: vec![keyword] }, &snapshot);

    // Act
    let spans = map.spans_on_line(LineIndex::new(1));

    // Assert
    assert!(spans.is_empty(), "unexpected spans: {spans:?}");
}

#[test]
fn apply_edits_when_the_map_is_empty_should_leave_it_empty() {
    // Arrange
    let mut buffer = TextBuffer::new("int a;\nint b;");
    let before = buffer.snapshot();
    let edits = [TextEdit::insert(ByteOffset::new(0), "x\n")];
    let after = buffer.apply(&edits).expect("a valid edit");
    let mut map = ClassificationMap::default();

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert!(texts_of(&map, &after).is_empty(), "an empty map has nothing to move");
}

#[test]
fn apply_edits_when_lines_and_parts_of_lines_are_untouched_should_keep_their_spans_on_their_text() {
    // Arrange
    let mut buffer = TextBuffer::new("int a;\nint b; int c;\nint d;");
    let before = buffer.snapshot();
    let mut map = ClassificationMap::default();
    let keywords = [0, 7, 14, 21].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD });
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans: keywords.to_vec() }, &before);
    let edits = [TextEdit::insert(ByteOffset::new(12), "xyz")];
    let after = buffer.apply(&edits).expect("a valid edit");

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert_eq!(lines_of(&map, &after), [vec![(0, 3, "keyword")], vec![(0, 3, "keyword"), (10, 13, "keyword")], vec![(0, 3, "keyword")]]);
    assert_eq!(texts_of(&map, &after).iter().map(|(_, text, _)| text.as_str()).collect::<Vec<_>>(), ["int"; 4]);
}

#[test]
fn apply_edits_when_typing_strictly_inside_a_span_should_extend_it() {
    // Arrange
    let mut buffer = TextBuffer::new("x = 1; // note");
    let before = buffer.snapshot();
    let mut map = ClassificationMap::default();
    let comment = ClassifiedSpan { range: ByteOffset::new(7)..before.length(), classification: COMMENT };
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans: vec![comment] }, &before);
    let edits = [TextEdit::insert(ByteOffset::new(11), "w")];
    let after = buffer.apply(&edits).expect("a valid edit");

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert_eq!(texts_of(&map, &after), [(0, "// nwote".to_owned(), "comment")]);
}

#[test]
fn apply_edits_when_typing_at_a_span_edge_should_leave_the_new_text_unclassified() {
    // Arrange
    let cases = [("at the span's start", 7, "// note".to_owned()), ("at the span's end", 14, "// note".to_owned())];

    for (case, offset, expected) in cases {
        let mut buffer = TextBuffer::new("x = 1; // note");
        let before = buffer.snapshot();
        let mut map = ClassificationMap::default();
        let comment = ClassifiedSpan { range: ByteOffset::new(7)..before.length(), classification: COMMENT };
        map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans: vec![comment] }, &before);
        let edits = [TextEdit::insert(ByteOffset::new(offset), "w")];
        let after = buffer.apply(&edits).expect("a valid edit");

        // Act
        map.apply_edits(&edits, &before, &after);

        // Assert
        assert_eq!(texts_of(&map, &after), [(0, expected, "comment")], "case: {case}");
    }
}

#[test]
fn apply_edits_when_a_whole_span_is_replaced_should_leave_the_new_text_unclassified() {
    // Arrange
    let mut buffer = TextBuffer::new("int a; int b;");
    let before = buffer.snapshot();
    let mut map = ClassificationMap::default();
    let keywords = [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD });
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans: keywords.to_vec() }, &before);
    let edits = [TextEdit::new(ByteOffset::new(0)..ByteOffset::new(3), "long")];
    let after = buffer.apply(&edits).expect("a valid edit");

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert_eq!(lines_of(&map, &after), [vec![(8, 11, "keyword")]]);
}

#[test]
fn apply_edits_when_a_deletion_cuts_into_a_span_should_keep_the_part_that_is_left() {
    // Arrange
    let cases = [
        ("inside the span", ByteOffset::new(9)..ByteOffset::new(12), "//te".to_owned()),
        ("across the span's start", ByteOffset::new(5)..ByteOffset::new(9), " note".to_owned()),
        ("across the span's end", ByteOffset::new(12)..ByteOffset::new(16), "// no".to_owned()),
    ];

    for (case, range, expected) in cases {
        let mut buffer = TextBuffer::new("x = 1; // note x;");
        let before = buffer.snapshot();
        let mut map = ClassificationMap::default();
        let comment = ClassifiedSpan { range: ByteOffset::new(7)..ByteOffset::new(14), classification: COMMENT };
        map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans: vec![comment] }, &before);
        let edits = [TextEdit::delete(range)];
        let after = buffer.apply(&edits).expect("a valid edit");

        // Act
        map.apply_edits(&edits, &before, &after);

        // Assert
        assert_eq!(texts_of(&map, &after), [(0, expected, "comment")], "case: {case}");
    }
}

#[test]
fn apply_edits_when_a_line_break_is_inserted_should_move_the_later_lines_spans_with_their_lines() {
    // Arrange
    let mut buffer = TextBuffer::new("int a;\nint b;");
    let before = buffer.snapshot();
    let mut map = ClassificationMap::default();
    let keywords = [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD });
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans: keywords.to_vec() }, &before);
    let edits = [TextEdit::insert(ByteOffset::new(0), "\n")];
    let after = buffer.apply(&edits).expect("a valid edit");

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert_eq!(lines_of(&map, &after), [vec![], vec![(0, 3, "keyword")], vec![(0, 3, "keyword")]]);
}

#[test]
fn apply_edits_when_a_line_break_is_inserted_inside_a_span_should_split_it_over_both_lines() {
    // Arrange
    let mut buffer = TextBuffer::new("// ab\nint c;");
    let before = buffer.snapshot();
    let mut map = ClassificationMap::default();
    let spans = vec![
        ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(5), classification: COMMENT },
        ClassifiedSpan { range: ByteOffset::new(6)..ByteOffset::new(9), classification: KEYWORD },
    ];
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans }, &before);
    let edits = [TextEdit::insert(ByteOffset::new(4), "\n")];
    let after = buffer.apply(&edits).expect("a valid edit");

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert_eq!(lines_of(&map, &after), [vec![(0, 4, "comment")], vec![(0, 1, "comment")], vec![(0, 3, "keyword")]]);
}

#[test]
fn apply_edits_when_a_line_break_is_deleted_should_join_the_spans_on_one_line() {
    // Arrange
    let mut buffer = TextBuffer::new("int a;\r\nint b;\nint c;");
    let before = buffer.snapshot();
    let mut map = ClassificationMap::default();
    let keywords = [0, 8, 15].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD });
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans: keywords.to_vec() }, &before);
    let edits = [TextEdit::delete(ByteOffset::new(6)..ByteOffset::new(8))];
    let after = buffer.apply(&edits).expect("a valid edit");

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert_eq!(lines_of(&map, &after), [vec![(0, 3, "keyword"), (6, 9, "keyword")], vec![(0, 3, "keyword")]]);
    assert!(map.spans_on_line(LineIndex::new(2)).is_empty(), "the joined text has two lines");
}

#[test]
fn apply_edits_when_whole_lines_are_deleted_should_move_the_later_lines_spans_up() {
    // Arrange
    let mut buffer = TextBuffer::new("int a;\nx;\ny;\nint b;");
    let before = buffer.snapshot();
    let mut map = ClassificationMap::default();
    let spans = vec![
        ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(3), classification: KEYWORD },
        ClassifiedSpan { range: ByteOffset::new(7)..ByteOffset::new(8), classification: VARIABLE },
        ClassifiedSpan { range: ByteOffset::new(10)..ByteOffset::new(11), classification: VARIABLE },
        ClassifiedSpan { range: ByteOffset::new(13)..ByteOffset::new(16), classification: KEYWORD },
    ];
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans }, &before);
    let edits = [TextEdit::delete(ByteOffset::new(7)..ByteOffset::new(13))];
    let after = buffer.apply(&edits).expect("a valid edit");

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert_eq!(lines_of(&map, &after), [vec![(0, 3, "keyword")], vec![(0, 3, "keyword")]]);
}

#[test]
fn apply_edits_when_several_edits_are_made_at_once_should_move_each_span_with_its_text() {
    // Arrange
    let mut buffer = TextBuffer::new("int a;\nint b;\nint c;");
    let before = buffer.snapshot();
    let mut map = ClassificationMap::default();
    let keywords = [0, 7, 14].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD });
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans: keywords.to_vec() }, &before);
    let edits = [
        TextEdit::insert(ByteOffset::new(0), "// x\n"),
        TextEdit::insert(ByteOffset::new(10), " long"),
        TextEdit::delete(ByteOffset::new(17)..ByteOffset::new(19)),
    ];
    let after = buffer.apply(&edits).expect("valid edits");

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert_eq!(after.to_text(), "// x\nint a;\nint long b;\nint;");
    assert_eq!(lines_of(&map, &after), [vec![], vec![(0, 3, "keyword")], vec![(0, 3, "keyword")], vec![(0, 3, "keyword")]]);
}

#[test]
fn apply_edits_when_a_deletion_ends_where_text_is_inserted_inside_a_span_should_color_the_new_text_too() {
    // Arrange
    let mut buffer = TextBuffer::new("aa");
    let before = buffer.snapshot();
    let mut map = ClassificationMap::default();
    let spans = vec![ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(2), classification: VARIABLE }];
    map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..ByteOffset::new(2), spans }, &before);
    let edits = [TextEdit::delete(ByteOffset::new(0)..ByteOffset::new(1)), TextEdit::insert(ByteOffset::new(1), "x")];
    let after = buffer.apply(&edits).expect("the edits are valid");

    // Act
    map.apply_edits(&edits, &before, &after);

    // Assert
    assert_eq!(texts_of(&map, &after), [(0, "xa".to_owned(), "variable")]);
}

#[test]
fn apply_edits_when_an_edit_ends_where_a_line_break_is_inserted_inside_a_span_should_leave_its_new_text_unclassified() {
    // Arrange
    let insert = |offset: usize, text: &str| TextEdit::insert(ByteOffset::new(offset), text);
    let cases = [
        ("an insertion before the break", "aa", [insert(1, "x"), insert(1, "\n")], vec![(0, "a"), (1, "a")]),
        ("text after the break", "aa", [insert(1, "x"), insert(1, "\r\ny")], vec![(0, "a"), (1, "ya")]),
        ("a replacement before the break", "aaa", [TextEdit::new(ByteOffset::new(1)..ByteOffset::new(2), "x"), insert(2, "\n")], vec![(0, "a"), (1, "a")]),
        (
            "the input the property test found",
            "\n\na\naa\n\n  a \n a\n aa",
            [insert(18, "x"), insert(18, "\n")],
            vec![(2, "a"), (3, "aa"), (5, "a"), (6, "a"), (7, "a"), (8, "a")],
        ),
    ];

    for (case, text, edits, expected) in cases {
        let mut buffer = TextBuffer::new(text);
        let before = buffer.snapshot();
        let mut map = ClassificationMap::default();
        let words = text.split(|character: char| character != 'a').scan(0, |start, word| {
            let range = ByteOffset::new(*start)..ByteOffset::new(*start + word.len());
            *start += word.len() + 1;
            Some(ClassifiedSpan { range, classification: VARIABLE })
        });
        let spans = words.filter(|span| span.range.start < span.range.end).collect();
        map.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans }, &before);
        let after = buffer.apply(&edits).expect("the edits are valid");

        // Act
        map.apply_edits(&edits, &before, &after);

        // Assert
        let expected: Vec<_> = expected.into_iter().map(|(line, colored)| (line, colored.to_owned(), "variable")).collect();
        assert_eq!(texts_of(&map, &after), expected, "case: {case}");
    }
}

#[test]
fn apply_moved_update_when_a_newer_update_was_about_some_lines_should_change_only_the_others() {
    // Arrange
    let snapshot = TextSnapshot::new("int a;\nint b;\nint c;", TextVersion::new(2));
    let update_of = |range: Range<usize>, classification| {
        let starts = [0, 7, 14].into_iter().filter(|start| range.contains(start));
        let spans = starts.map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification });
        ClassificationUpdate { range: ByteOffset::new(range.start)..ByteOffset::new(range.end), spans: spans.collect() }
    };
    let mut map = ClassificationMap::default();
    map.apply_moved_update(&update_of(0..7, COMMENT), TextVersion::new(2), &snapshot);

    // Act
    map.apply_moved_update(&update_of(0..20, KEYWORD), TextVersion::new(1), &snapshot);

    // Assert
    assert_eq!(lines_of(&map, &snapshot), [vec![(0, 3, "comment")], vec![(0, 3, "keyword")], vec![(0, 3, "keyword")]]);
}

#[test]
fn apply_moved_update_when_text_is_classified_the_same_again_should_keep_the_version_it_has_been_so_since() {
    // Arrange
    let snapshot = TextSnapshot::new("abcdef", TextVersion::new(2));
    let update_of = |range: Range<usize>, classification| ClassificationUpdate {
        range: ByteOffset::new(0)..ByteOffset::new(6),
        spans: vec![ClassifiedSpan { range: ByteOffset::new(range.start)..ByteOffset::new(range.end), classification }],
    };
    let cases = [
        ("the same", update_of(1..4, KEYWORD), TextVersion::new(1)),
        ("a part", update_of(2..3, KEYWORD), TextVersion::new(1)),
        ("more text", update_of(1..5, KEYWORD), TextVersion::new(2)),
        ("something else", update_of(1..4, COMMENT), TextVersion::new(2)),
    ];

    for (case, update, expected) in cases {
        let mut map = ClassificationMap::default();
        map.apply_moved_update(&update_of(1..4, KEYWORD), TextVersion::new(1), &snapshot);

        // Act
        map.apply_moved_update(&update, TextVersion::new(2), &snapshot);

        // Assert
        let versions: Vec<_> = map.spans_on_line(LineIndex::new(0)).iter().map(|span| span.version).collect();
        assert_eq!(versions, [expected], "case: {case}");
    }
}

/// Returns the classification's name at each byte of `snapshot`, however its spans are cut.
fn classified_bytes(map: &ClassificationMap, snapshot: &TextSnapshot) -> Vec<Vec<Option<&'static str>>> {
    lines_of(map, snapshot)
        .into_iter()
        .enumerate()
        .map(|(line, spans)| {
            let length = snapshot.line_text(LineIndex::new(line)).map_or(0, |text| text.len());
            (0..length).map(|byte| spans.iter().find(|(start, end, _)| (*start..*end).contains(&byte)).map(|(_, _, name)| *name)).collect()
        })
        .collect()
}

proptest! {
    /// Covers UNDOREDO-035: many edits made at once color the text as they do one after the other.
    #[test]
    fn apply_edits_when_many_edits_are_made_at_once_should_leave_what_one_by_one_leaves(
        text in "[ab \n]{0,60}",
        edits in collection::vec((0_usize..=60, 0_usize..=60, "[xy\n]{0,4}"), 0..8),
    ) {
        // Arrange
        let mut buffer = TextBuffer::new(&text);
        let before = buffer.snapshot();
        let words = text.split_inclusive(|character: char| character != 'a').scan(0, |start, word| {
            let range = ByteOffset::new(*start)..ByteOffset::new(*start + word.trim_end_matches(|character: char| character != 'a').len());
            *start += word.len();
            Some(ClassifiedSpan { range, classification: VARIABLE })
        });
        let spans = words.filter(|span| span.range.start < span.range.end).collect();
        let mut at_once = ClassificationMap::default();
        at_once.apply_update(&ClassificationUpdate { range: ByteOffset::new(0)..before.length(), spans }, &before);
        let mut one_by_one = at_once.clone();
        let mut ends: Vec<ByteOffset> = edits.iter().flat_map(|(start, end, _)| [*start, *end]).map(|end| ByteOffset::new(end.min(text.len()))).collect();
        ends.sort_unstable();
        let edits: Vec<TextEdit> =
            ends.as_chunks::<2>().0.iter().zip(&edits).map(|([start, end], (_, _, new_text))| TextEdit::new(*start..*end, new_text.clone())).collect();
        let mut single_buffer = TextBuffer::new(&text);

        // Act
        let after = buffer.apply(&edits).expect("the edits are valid");
        at_once.apply_edits(&edits, &before, &after);
        for edit in edits.iter().rev() {
            let single_before = single_buffer.snapshot();
            let single_after = single_buffer.apply(slice::from_ref(edit)).expect("the edit is valid");
            one_by_one.apply_edits(slice::from_ref(edit), &single_before, &single_after);
        }

        // Assert
        prop_assert_eq!(classified_bytes(&at_once, &after), classified_bytes(&one_by_one, &single_buffer.snapshot()));
    }
}
