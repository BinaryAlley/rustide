//! Unit tests for [`TextComparison`]: the differences between two texts by line and by word (COMPARE-001 to COMPARE-008).

use std::{ops::Range, sync::atomic::AtomicBool};

use proptest::prelude::*;

use crate::{ComparedRow, ComparedSide, LineIndex, TextComparison, TextDifference, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

/// Compares two texts to the end.
fn compare(left: &str, right: &str, white_space: WhiteSpaceAtEnds) -> TextComparison {
    let (left, right) = (TextSnapshot::new(left, TextVersion::default()), TextSnapshot::new(right, TextVersion::default()));
    TextComparison::try_new(&left, &right, white_space, &AtomicBool::new(false)).expect("nobody stops the comparison")
}

/// Returns every row of `comparison`.
fn rows(comparison: &TextComparison) -> Vec<ComparedRow> {
    (0..comparison.row_count()).filter_map(|row| comparison.row(row)).collect()
}

/// Returns every difference of `comparison`.
fn differences(comparison: &TextComparison) -> Vec<TextDifference> {
    (0..comparison.difference_count()).filter_map(|index| comparison.difference(index)).collect()
}

/// Returns the lines of one side with their changed words in brackets, joined by line feeds.
fn marked(comparison: &TextComparison, side: ComparedSide) -> String {
    let text = comparison.text(side);
    let lines = (0..text.line_count()).map(|index| {
        let line = LineIndex::new(index);
        let mut shown = text.line_text(line).expect("the line is in the text").into_owned();
        for word in comparison.changed_words(side, line).into_iter().rev() {
            shown.insert(word.end.get(), ']');
            shown.insert(word.start.get(), '[');
        }
        shown
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Returns both sides as [`marked`] shows them.
fn both_marked(comparison: &TextComparison) -> (String, String) {
    (marked(comparison, ComparedSide::Left), marked(comparison, ComparedSide::Right))
}

/// Covers COMPARE-003: which words are marked.
#[test]
fn changed_words_when_lines_changed_should_mark_whole_words() {
    let cases = [
        ("a letter of a word", "int count = 1;", "int counts = 1;", "int [count] = 1;", "int [counts] = 1;"),
        ("upper and lower case", "var Name;", "var name;", "var [Name];", "var [name];"),
        ("letters, digits and underscores are one word", "a_1 = é2;", "a_2 = é3;", "[a_1] = [é2];", "[a_2] = [é3];"),
        (
            "words that touch are one mark",
            "(int Id, string Name)",
            "(int Id, string Name, string Color)",
            "(int Id, string Name)",
            "(int Id, string Name[, string Color])",
        ),
        ("equal white space separates marks", "keep one two", "keep three four", "keep [one] [two]", "keep [three] [four]"),
        ("white space inside a line", "a = b", "a  =  b", "a[ ]=[ ]b", "a[  ]=[  ]b"),
        ("every other character by itself", "x += 1;", "x -= 1;", "x [+]= 1;", "x [-]= 1;"),
        ("a character of four bytes", "x 😀;", "x 😁;", "x [😀];", "x [😁];"),
    ];
    for (case, left, right, marked_left, marked_right) in cases {
        // Act
        let comparison = compare(left, right, WhiteSpaceAtEnds::Counted);

        // Assert
        assert_eq!(both_marked(&comparison), (marked_left.to_owned(), marked_right.to_owned()), "{case}");
    }
}

/// Covers COMPARE-003: the lines of a difference are compared as a whole, a mark ends with its line, and white space before a line is marked only when nothing
/// else of that line changed.
#[test]
fn changed_words_when_several_lines_changed_should_compare_them_as_a_whole() {
    let cases = [
        ("a line was put before", "call(one);", "new(two);\ncall(three);", "call([one]);", "[new(two);]\ncall([three]);"),
        ("a call was broken into lines", "call(one, two);", "call(\n    one,\n    two);", "call(one,[ ]two);", "call(\n[    ]one,\n[    ]two);"),
        ("a mark in each line", "a\nb;", "a, c\nd, b;", "a\nb;", "a[, c]\n[d, ]b;"),
        ("the indentation and a word", "  a = 1;", "    a = 2;", "  a = [1];", "    a = [2];"),
        ("the indentation alone", "  a = 1;", "    a = 1;", "[  ]a = 1;", "[    ]a = 1;"),
        ("white space at the end", "a = 1;", "a = 1;  ", "a = 1;", "a = 1;[  ]"),
    ];
    for (case, left, right, marked_left, marked_right) in cases {
        // Act
        let comparison = compare(left, right, WhiteSpaceAtEnds::Counted);

        // Assert
        assert_eq!(both_marked(&comparison), (marked_left.to_owned(), marked_right.to_owned()), "{case}");
    }
}

/// Covers COMPARE-003: without a word in common, and where one side has no line, nothing is marked.
#[test]
fn changed_words_when_only_white_space_is_common_should_mark_nothing() {
    let cases =
        [("nothing in common", "one two", "three four"), ("added", "a\nb", "a\nnew line\nb"), ("removed", "a\nold line\nb", "a\nb"), ("equal", "a b", "a b")];
    for (case, left, right) in cases {
        // Act
        let comparison = compare(left, right, WhiteSpaceAtEnds::Counted);

        // Assert
        assert_eq!(both_marked(&comparison), (left.to_owned(), right.to_owned()), "{case}");
    }
}

/// Covers COMPARE-003: a difference of more than 1,000 lines or 100,000 characters on a side is not compared by word; one of just so many is.
#[test]
fn changed_words_when_a_difference_is_very_large_should_mark_nothing() {
    let lines = |count: usize| vec!["common x"; count].join("\n");
    let characters = |count: usize| ["common ", &"é".repeat(count - 7)].concat();
    let cases = [
        ("as many lines as allowed", lines(1_000), true),
        ("a line more", lines(1_001), false),
        ("as many characters as allowed", characters(100_000), true),
        ("a character more", characters(100_001), false),
    ];
    for (case, large, has_words) in cases {
        for (left, right) in [(large.as_str(), "common y"), ("common y", large.as_str())] {
            // Act
            let comparison = compare(left, right, WhiteSpaceAtEnds::Counted);

            // Assert
            let (marked_left, marked_right) = both_marked(&comparison);
            assert_eq!(marked_left.contains('[') && marked_right.contains('['), has_words, "{case}");
        }
    }
}

/// Covers COMPARE-004: spaces and tabs at both ends of a line do not count, those inside it do, and the number of lines that are equal only because of that is
/// told.
#[test]
fn try_new_when_white_space_at_the_ends_is_ignored_should_compare_the_rest() {
    let cases = [
        ("the start", "  a", "\ta", 0, 1),
        ("the end", "a", "a \t", 0, 1),
        ("a line of white space", "x\n   \ny", "x\n\ny", 0, 1),
        ("inside", "a b", "a  b", 1, 0),
        ("another kind of space", "a", "\u{a0}a", 1, 0),
        ("equal", " a", " a", 0, 0),
        ("some of each", " a\nb\nc\n d", "a\nx\nc\nd", 1, 2),
    ];
    for (case, left, right, difference_count, hidden_count) in cases {
        // Act
        let comparison = compare(left, right, WhiteSpaceAtEnds::Ignored);

        // Assert
        assert_eq!((comparison.difference_count(), comparison.hidden_line_count()), (difference_count, hidden_count), "{case}");
    }
}

/// Covers COMPARE-004: words are marked without the white space that is ignored.
#[test]
fn changed_words_when_white_space_at_the_ends_is_ignored_should_not_mark_it() {
    // Act
    let comparison = compare("  a = 1; \n  b;", "\ta = 2;\n      b;\n    c;  ", WhiteSpaceAtEnds::Ignored);

    // Assert
    assert_eq!(both_marked(&comparison), ("  a = [1]; \n  b;".to_owned(), "\ta = [2];\n      b;\n    c;  ".to_owned()));
}

/// Covers COMPARE-001, COMPARE-004 and COMPARE-005: with white space counted, any of it makes a difference; the kind of line break never does, a line break
/// at the end of the text does.
#[test]
fn try_new_when_texts_differ_in_little_should_go_by_the_text_of_lines() {
    let cases = [("a", "a ", 1), ("A", "a", 1), ("a\r\nb\r\n", "a\nb\n", 0), ("a\rb", "a\nb", 0), ("a\n", "a", 1), ("", "", 0)];
    for (left, right, difference_count) in cases {
        // Act
        let comparison = compare(left, right, WhiteSpaceAtEnds::Counted);

        // Assert
        assert_eq!((comparison.difference_count(), comparison.hidden_line_count()), (difference_count, 0), "{left:?}, {right:?}");
    }
}

/// Covers COMPARE-001 and COMPARE-002: each difference names its rows and its lines on both sides, also the place where a side has none.
#[test]
fn difference_when_there_are_several_should_name_rows_and_lines() {
    // Arrange
    let lines = |start: usize, end: usize| LineIndex::new(start)..LineIndex::new(end);

    // Act
    let comparison = compare("a\nb\nc\nd\ne", "a\nx\ny\nc\ne\nf", WhiteSpaceAtEnds::Counted);

    // Assert
    let expected = [
        TextDifference { rows: 1..3, left_lines: lines(1, 2), right_lines: lines(1, 3) },
        TextDifference { rows: 4..5, left_lines: lines(3, 4), right_lines: lines(4, 4) },
        TextDifference { rows: 6..7, left_lines: lines(5, 5), right_lines: lines(5, 6) },
    ];
    assert_eq!(differences(&comparison), expected);
    assert_eq!(comparison.difference(3), None);
    assert_eq!((comparison.changed_line_count(ComparedSide::Left), comparison.changed_line_count(ComparedSide::Right)), (2, 3));
}

/// Covers COMPARE-002: what a view asks to go from a row to the differences near it.
#[test]
fn first_difference_after_when_given_a_row_should_be_the_first_that_ends_behind_it() {
    // Arrange
    let comparison = compare("a\nb\nc\nd", "a\nx\ny\nc\nz", WhiteSpaceAtEnds::Counted);

    // Act
    let found: Vec<usize> = (0..6).map(|row| comparison.first_difference_after(row)).collect();

    // Assert: the differences are the rows 1 to 2 and the row 4.
    assert_eq!(found, [0, 0, 0, 1, 1, 2]);
}

#[test]
fn row_when_past_the_end_should_be_none() {
    // Arrange
    let comparison = compare("a", "a\nb", WhiteSpaceAtEnds::Counted);

    // Act
    let found = [comparison.row(2), comparison.row(usize::MAX)];

    // Assert
    assert_eq!(found, [None, None]);
    assert_eq!(comparison.row_of(ComparedSide::Left, LineIndex::new(1)), None);
    assert_eq!(comparison.changed_words(ComparedSide::Left, LineIndex::new(usize::MAX)), []);
}

/// Covers COMPARE-006: the result names the versions of both texts.
#[test]
fn text_when_compared_should_be_the_snapshot_of_that_side() {
    // Arrange
    let left = TextSnapshot::new("a", TextVersion::default());
    let right = TextSnapshot::new("b", TextVersion::default().next());

    // Act
    let comparison = TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");

    // Assert
    assert_eq!((comparison.text(ComparedSide::Left), comparison.text(ComparedSide::Right)), (&left, &right));
}

/// Covers COMPARE-006: a comparison that is no longer needed gives no result.
#[test]
fn try_new_when_stopped_should_return_none() {
    // Arrange
    let text = TextSnapshot::new("a\nb", TextVersion::default());

    // Act
    let comparison = TextComparison::try_new(&text, &text, WhiteSpaceAtEnds::Counted, &AtomicBool::new(true));

    // Assert
    assert_eq!(comparison, None);
}

/// Lines with words of which many are equal, joined by line feeds.
fn texts() -> impl Strategy<Value = String> {
    let line = prop::collection::vec(prop::sample::select(vec!["", " ", "\t", "a", "b", "é", ";", "a b"]), 0..5).prop_map(|words| words.concat());
    prop::collection::vec(line, 0..10).prop_map(|lines| lines.join("\n"))
}

/// Returns `text` without what `comparison` marks on `side`, line breaks and white space.
fn unmarked_words(comparison: &TextComparison, side: ComparedSide, difference: &TextDifference) -> String {
    let lines = match side {
        ComparedSide::Left => difference.left_lines.clone(),
        ComparedSide::Right => difference.right_lines.clone(),
    };
    let mut rest = String::new();
    for line in (lines.start.get()..lines.end.get()).map(LineIndex::new) {
        let mut text = comparison.text(side).line_text(line).expect("the line is in the text").into_owned();
        for word in comparison.changed_words(side, line).into_iter().rev() {
            text.replace_range(word.start.get()..word.end.get(), "");
        }
        rest.extend(text.chars().filter(|character| !character.is_whitespace()));
    }
    rest
}

proptest! {
    /// Covers COMPARE-001, COMPARE-002 and COMPARE-007: whatever the texts are, each line of each side is there once and in order, lines beside each other
    /// outside of differences are equal, and each line is found in its row.
    #[test]
    fn row_when_given_any_two_texts_should_lose_no_line(left in texts(), right in texts(), is_ignoring in any::<bool>()) {
        // Arrange
        let white_space = if is_ignoring { WhiteSpaceAtEnds::Ignored } else { WhiteSpaceAtEnds::Counted };

        // Act
        let comparison = compare(&left, &right, white_space);

        // Assert
        let rows = rows(&comparison);
        prop_assert_eq!(rows.len(), comparison.row_count());
        for (side, text) in [(ComparedSide::Left, &left), (ComparedSide::Right, &right)] {
            let line_of = |row: &ComparedRow| match side { ComparedSide::Left => row.left, ComparedSide::Right => row.right };
            let lines: Vec<usize> = rows.iter().filter_map(line_of).map(LineIndex::get).collect();
            prop_assert_eq!(lines, (0..text.split('\n').count()).collect::<Vec<_>>());
            for (index, row) in rows.iter().enumerate() {
                if let Some(line) = line_of(row) {
                    prop_assert_eq!(comparison.row_of(side, line), Some(index));
                }
            }
        }
        let shown = |line: Option<LineIndex>, text: &str| {
            let line = line.and_then(|index| text.split('\n').nth(index.get())).map(str::to_owned);
            if is_ignoring { line.map(|line| line.trim_matches([' ', '\t']).to_owned()) } else { line }
        };
        let differing: Vec<usize> = differences(&comparison).into_iter().flat_map(|difference| difference.rows).collect();
        for (index, row) in rows.iter().enumerate() {
            prop_assert_eq!(row.is_equal, shown(row.left, &left) == shown(row.right, &right));
            prop_assert_eq!(row.is_equal, !differing.contains(&index));
        }
    }

    /// Covers COMPARE-003 and COMPARE-007: what is not marked in a difference is the same on both sides, unless no word is marked at all.
    #[test]
    fn changed_words_when_given_any_two_texts_should_leave_the_same_on_both_sides(left in texts(), right in texts()) {
        // Act
        let comparison = compare(&left, &right, WhiteSpaceAtEnds::Counted);

        // Assert
        for difference in differences(&comparison) {
            let count = |side, lines: &Range<LineIndex>| {
                (lines.start.get()..lines.end.get()).map(|line| comparison.changed_words(side, LineIndex::new(line)).len()).sum::<usize>()
            };
            if count(ComparedSide::Left, &difference.left_lines) + count(ComparedSide::Right, &difference.right_lines) > 0 {
                let (one, other) = (unmarked_words(&comparison, ComparedSide::Left, &difference), unmarked_words(&comparison, ComparedSide::Right, &difference));
                prop_assert_eq!(one, other);
            }
        }
    }
}
