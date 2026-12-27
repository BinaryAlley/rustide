//! Unit tests for [`TextComparison`]: the differences between two texts by line and by word (COMPARE-001 to COMPARE-008).

use std::{ops::Range, sync::atomic::AtomicBool};

use proptest::prelude::*;

use crate::{
    ByteOffset, ComparedRow, ComparedSide, LineIndex, TextBuffer, TextComparison, TextDifference, TextEdit, TextSnapshot, TextVersion, WhiteSpaceAtEnds,
};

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
    marked_with(comparison, side, ['[', ']'])
}

/// Returns what [`marked`] does, with `start` and `end` around the words.
fn marked_with(comparison: &TextComparison, side: ComparedSide, [start, end]: [char; 2]) -> String {
    let text = comparison.text(side);
    let lines = (0..text.line_count()).map(|index| {
        let line = LineIndex::new(index);
        let mut shown = text.line_text(line).expect("the line is in the text").into_owned();
        for word in comparison.changed_words(side, line).into_iter().rev() {
            shown.insert(word.end.get(), end);
            shown.insert(word.start.get(), start);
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
        ("letters, digits and underscores are one word", "use(a_1, é2);", "use(a_2, é3);", "use([a_1], [é2]);", "use([a_2], [é3]);"),
        (
            "words that touch are one mark",
            "(int Id, string Name)",
            "(int Id, string Name, string Color)",
            "(int Id, string Name)",
            "(int Id, string Name[, string Color])",
        ),
        ("equal white space separates marks", "keep all of one two", "keep all of three four", "keep all of [one] [two]", "keep all of [three] [four]"),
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

/// Covers COMPARE-003: which of several equally long results is taken, in lines shaped like those of the operator's comparison of 27 December 2026.
#[test]
fn changed_words_when_several_results_are_as_long_should_take_the_one_that_is_expected() {
    let cases = [
        ("the first of two equal brackets is the old one", "[kind.Round]);", "[kind.Round],\n[]);", "[kind.Round]);", "[kind.Round]{,}\n{[]});"),
        (
            "spaces near the start are matched before words behind them",
            "the season was long and the gate at the north side is closed by hand every evening, slow in rain\npears may never fill a wide basket of green leaves, and then one farmer who waits there longer will lose everything",
            "the season was long and the gate at the north side is closed by hand every evening, slow in snow\nThe basket of apples is not empty, and then a cart with fresh fruit from many gardens comes home",
            "the season was long and the gate at the north side is closed by hand every evening, slow in {rain}\n{pears} {may} {never} {fill} {a} {wide} {basket of green leaves}, and then \
             {one} {farmer} {who} {waits} {there} {longer} {will} {lose} {everything}",
            "the season was long and the gate at the north side is closed by hand every evening, slow in {snow}\n{The} {basket} {of} {apples} {is} {not} {empty}, and then \
             {a cart} {with} {fresh} {fruit} {from} {many} {gardens} {comes} {home}",
        ),
        (
            "words near the end are matched as late as possible",
            "red green blue black white brown Make(Plan plan, string path)",
            "one two three four five six Make(Plan plan, List<string> shapes, string path, string index)",
            "{red} {green} {blue} {black} {white} {brown} Make(Plan plan, string path)",
            "{one} {two} {three} {four} {five} {six} Make(Plan plan, {List<string> shapes, }string path{, string index})",
        ),
        ("an added part begins behind what is the same", "// crop is ripe", "// crop of the farm is ripe", "// crop is ripe", "// crop {of the farm }is ripe"),
        (
            "an added line before one that begins alike moves down too",
            "x\n// <a>One",
            "x\n// <b>Two</b>\n// <a>One, two",
            "x\n// <a>One",
            "x\n// <{b>Two</b>}\n{// <}a>One{, two}",
        ),
    ];
    for (case, left, right, marked_left, marked_right) in cases {
        // Act
        let comparison = compare(left, right, WhiteSpaceAtEnds::Ignored);

        // Assert
        let marked = [ComparedSide::Left, ComparedSide::Right].map(|side| marked_with(&comparison, side, ['{', '}']));
        assert_eq!(marked, [marked_left.to_owned(), marked_right.to_owned()], "{case}");
    }
}

/// Covers COMPARE-003: several equal characters of an operator are one word, brackets are not.
#[test]
fn changed_words_when_an_operator_repeats_a_character_should_take_it_as_one_word() {
    let cases = [
        ("an operator", "if (left == right)", "if (left = right)", "if (left [==] right)", "if (left [=] right)"),
        ("a comment", "/// a b c", "// a b c", "[///] a b c", "[//] a b c"),
        ("brackets", "f(g(x));", "f(x);", "f([g(]x)[)];", "f(x);"),
    ];
    for (case, left, right, marked_left, marked_right) in cases {
        // Act
        let comparison = compare(left, right, WhiteSpaceAtEnds::Ignored);

        // Assert
        assert_eq!(both_marked(&comparison), (marked_left.to_owned(), marked_right.to_owned()), "{case}");
    }
}

/// Covers COMPARE-003: without enough words in common nothing is marked. White space does not count, and the side with fewer words decides.
#[test]
fn changed_words_when_too_little_is_common_should_mark_nothing() {
    let cases = [
        ("half of the words", "a = b;", "c = d;", false),
        ("more than half", "int a = b;", "int c = d;", true),
        ("much white space", "one two three four", "five six seven four", false),
        ("few words in many", "path);", "path,\nindex, other, further, names, of, places);", true),
        ("a sentence written anew", "// Pears are picked by hand while they are hard.", "// Pears ripen in boxes, because on a tree they get soft.", false),
    ];
    for (case, left, right, has_marks) in cases {
        // Act
        let comparison = compare(left, right, WhiteSpaceAtEnds::Ignored);

        // Assert
        let (marked_left, marked_right) = both_marked(&comparison);
        assert_eq!(marked_left.contains('[') || marked_right.contains('['), has_marks, "{case}: {marked_left:?}, {marked_right:?}");
    }
}

/// Covers COMPARE-002: of several results with as many equal lines, the one with the earliest lines of the left text is taken; and of equal lines that follow
/// each other the last one is the new one.
#[test]
fn row_when_several_results_have_as_many_equal_lines_should_take_the_earliest() {
    let cases = [
        ("one of two lines", "{\nkey\nold\nend\n}", "{\nnote\nend\nkey\nnew\n}", vec!["{={", "-|note", "-|end", "key=key", "old|new", "end|-", "}=}"]),
        ("a block like the one before", "a {\n}\n\nc", "a {\n}\n\nb {\n}\n\nc", vec!["a {=a {", "}=}", "=", "-|b {", "-|}", "-|", "c=c"]),
        ("a blank line at the end of the text", "a\n", "a\n\nb\n", vec!["a=a", "-|", "-|b", "="]),
    ];
    for (case, left, right, expected) in cases {
        // Act
        let comparison = compare(left, right, WhiteSpaceAtEnds::Counted);

        // Assert
        assert_eq!(drawn(&comparison), expected, "{case}");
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
    let lines = |count: usize| vec!["one common x"; count].join("\n");
    let characters = |count: usize| ["one common ", &"é".repeat(count - 11)].concat();
    let cases = [
        ("as many lines as allowed", lines(1_000), true),
        ("a line more", lines(1_001), false),
        ("as many characters as allowed", characters(100_000), true),
        ("a character more", characters(100_001), false),
    ];
    for (case, large, has_words) in cases {
        for (left, right) in [(large.as_str(), "one common y"), ("one common y", large.as_str())] {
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

/// Covers COMPARE-004 and COMPARE-086: a comparison tells whether white space at the ends was ignored, also when nothing differs.
#[test]
fn white_space_when_a_comparison_was_made_should_be_what_it_was_made_with() {
    for white_space in [WhiteSpaceAtEnds::Counted, WhiteSpaceAtEnds::Ignored] {
        // Act
        let comparison = compare("a", "a", white_space);

        // Assert
        assert_eq!(comparison.white_space(), white_space);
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
fn is_same_when_compared_anew_or_mapped_should_be_false() {
    // Arrange
    let comparison = compare("same\nold", "same\nnew", WhiteSpaceAtEnds::Counted);
    let anew = compare("same\nold", "same\nnew", WhiteSpaceAtEnds::Counted);
    let (before_edit, buffer) = edited("same\nold", "same\nnew", "new", "newer");
    let mapped = before_edit.mapped(ComparedSide::Right, &buffer).expect("the buffer knows the version");
    let cases = [
        ("a clone", &comparison, comparison.clone(), true),
        ("compared anew", &comparison, anew, false),
        ("mapped to an edited text", &before_edit, mapped, false),
    ];

    for (case, one, other, expected) in cases {
        // Act
        let is_same = one.is_same(&other);

        // Assert
        assert_eq!(is_same, expected, "{case}");
    }
}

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

/// Returns the rows of `comparison` as a person sees them: the line of each side, or `-` for a gap, with `=` between equal lines and `|` between others.
fn drawn(comparison: &TextComparison) -> Vec<String> {
    let shown = |side: ComparedSide, line: Option<LineIndex>| {
        line.map_or_else(|| "-".to_owned(), |index| comparison.text(side).line_text(index).expect("the line is in the text").into_owned())
    };
    let draw =
        |row: &ComparedRow| format!("{}{}{}", shown(ComparedSide::Left, row.left), if row.is_equal { '=' } else { '|' }, shown(ComparedSide::Right, row.right));
    rows(comparison).iter().map(draw).collect()
}

/// Returns the comparison of `left` with `right`, and a buffer in which the only place with `old` in the right text has become `new`.
fn edited(left: &str, right: &str, old: &str, new: &str) -> (TextComparison, TextBuffer) {
    let mut buffer = TextBuffer::new(right);
    let start = right.find(old).expect("the text to replace is there");
    let range = ByteOffset::new(start)..ByteOffset::new(start + old.len());
    buffer.apply(&[TextEdit::new(range, new)]).expect("the range is in the text");
    (compare(left, right, WhiteSpaceAtEnds::Counted), buffer)
}

/// What is edited, the left text, the right one, what is replaced in it, by what, and the rows afterwards.
type EditedCase = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static [&'static str]);

/// Covers COMPARE-006 (and what COMPARE-050 needs of it): after an edit, every line that was not edited keeps its row and its color, an edited one keeps those
/// it had, and lines that came or went have a gap beside them.
#[test]
fn mapped_when_the_right_text_was_edited_should_have_the_same_lines_beside_each_other() {
    let cases: [EditedCase; 13] = [
        ("inside an equal line", "a\nb\nc", "a\nb\nc", "b", "bx", &["a=a", "b=bx", "c=c"]),
        ("inside a changed line", "a\nb\nc", "a\nx\nc", "x", "xy", &["a=a", "b|xy", "c=c"]),
        ("a line was put before", "a\nb\nc", "a\nx\nc", "a", "new\na", &["a=new", "b|a", "-|x", "c=c"]),
        ("a line was put after an equal one", "a\nb\nc", "a\nb\nc", "b", "b\nnew", &["a=a", "b=b", "-|new", "c=c"]),
        ("a line was broken", "a\nbb\nc", "a\nbb\nc", "bb", "b\nb", &["a=a", "bb=b", "-|b", "c=c"]),
        ("a line became two", "a\nb\nc", "a\nb\nc", "b\n", "x\ny\n", &["a=a", "b=x", "-|y", "c=c"]),
        ("an equal line was deleted", "a\nb\nc", "a\nb\nc", "b\n", "", &["a=a", "b|-", "c=c"]),
        ("two lines were joined", "a\nb\nc", "a\nb\nc", "a\nb", "ab", &["a=ab", "b|-", "c=c"]),
        ("the added line was deleted", "a\nc", "a\nb\nc", "b\n", "", &["a=a", "c=c"]),
        ("the last added line was deleted", "a", "a\nb", "\nb", "", &["a=a"]),
        ("the line before a difference was deleted", "a\nb\nc", "a\nx\nc", "a\n", "", &["a|x", "b|-", "c=c"]),
        ("from one difference to the next", "a\nb\nc\nd\ne", "a\nx\nc\ny\ne", "x\nc\ny", "z", &["a=a", "b|z", "c|-", "d|-", "e=e"]),
        ("all of it", "a\nb", "x\nb", "x\nb", "", &["a|", "b|-"]),
    ];
    for (case, left, right, old, new, expected) in cases {
        // Arrange
        let (comparison, buffer) = edited(left, right, old, new);

        // Act
        let mapped = comparison.mapped(ComparedSide::Right, &buffer).expect("the buffer knows the version");

        // Assert
        assert_eq!(drawn(&mapped), expected, "{case}");
        assert_eq!(mapped.text(ComparedSide::Right), &buffer.snapshot(), "{case}");
    }
}

/// Covers COMPARE-006: the marks of words move with their text, and what is typed at a mark belongs to it.
#[test]
fn changed_words_when_mapped_should_move_with_the_text() {
    let (left, right) = ("a\ncall(one);\nb", "a\ncall(two);\nb");
    let cases = [
        ("above", "a\n", "a\nnew\n", "a\nnew\ncall([two]);\nb"),
        ("before it in the line", "call", "recall", "a\nrecall([two]);\nb"),
        ("at its end", "two", "twox", "a\ncall([twox]);\nb"),
        ("inside it", "two", "t\nwo", "a\ncall([t]\n[wo]);\nb"),
        ("below", "b", "", "a\ncall([two]);\n"),
        ("the word was deleted", "two", "", "a\ncall();\nb"),
    ];
    for (case, old, new, expected) in cases {
        // Arrange
        let (comparison, buffer) = edited(left, right, old, new);

        // Act
        let mapped = comparison.mapped(ComparedSide::Right, &buffer).expect("the buffer knows the version");

        // Assert
        assert_eq!(both_marked(&mapped), ("a\ncall([one]);\nb".to_owned(), expected.to_owned()), "{case}");
    }
}

/// Covers COMPARE-006: each side is mapped by itself, always from what was compared, so mapping again after a further edit is right too.
#[test]
fn mapped_when_both_texts_were_edited_should_follow_both() {
    // Arrange
    let comparison = compare("a\nb\nc\nd", "a\nb\nc\ne", WhiteSpaceAtEnds::Counted);
    let (mut left, mut right) = (TextBuffer::new("a\nb\nc\nd"), TextBuffer::new("a\nb\nc\ne"));
    let insert = |buffer: &mut TextBuffer, offset: usize, text: &str| {
        buffer.apply(&[TextEdit::insert(ByteOffset::new(offset), text)]).expect("the place is in the text");
    };
    insert(&mut right, 2, "new\n");
    let once = comparison.mapped(ComparedSide::Right, &right).expect("the buffer knows the version");
    insert(&mut right, 0, "first\n");
    insert(&mut left, 4, "old\n");

    // Act
    let mapped = once.mapped(ComparedSide::Right, &right).and_then(|mapped| mapped.mapped(ComparedSide::Left, &left)).expect("both buffers know the version");

    // Assert
    assert_eq!(drawn(&mapped), ["-|first", "a=a", "-|new", "b=b", "old|-", "c=c", "d|e"]);
    assert_eq!((mapped.changed_line_count(ComparedSide::Left), mapped.changed_line_count(ComparedSide::Right)), (2, 3));
}

/// Covers COMPARE-006 and COMPARE-086: line breaks that become others leave every line beside the one it was beside, and where two of them become one a line
/// goes.
#[test]
fn mapped_when_line_breaks_become_others_should_keep_the_lines_beside_each_other() {
    let edit = |start: usize, end: usize, text: &str| TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), text);
    let cases = [
        ("every line break", "a\r\nb\r\nc", vec![edit(1, 3, "\n"), edit(4, 6, "\r")], "a\nb\rc", 0),
        ("only half of one", "a\r\nb\r\nc", vec![edit(2, 3, "")], "a\rb\r\nc", 0),
        ("one that goes", "a\r\nb\r\nc", vec![edit(1, 3, "")], "ab\r\nc", 1),
        ("one behind a return that stays", "a\r\rb", vec![edit(2, 3, "\n")], "a\r\nb", 1),
        ("one before a line feed that stays", "a\n\nb", vec![edit(1, 2, "\r")], "a\r\nb", 1),
    ];
    for (case, before, edits, after, gone_count) in cases {
        // Arrange
        let mut buffer = TextBuffer::new(before);
        let comparison = compare(before, before, WhiteSpaceAtEnds::Counted);
        buffer.apply(&edits).expect("the edits fit the text");

        // Act
        let mapped = comparison.mapped(ComparedSide::Right, &buffer).expect("the buffer knows the version");

        // Assert
        let right_lines: Vec<usize> = rows(&mapped).iter().filter_map(|row| row.right).map(LineIndex::get).collect();
        assert_eq!(buffer.snapshot().to_text(), after, "{case}");
        assert_eq!(right_lines, (0..buffer.snapshot().line_count()).collect::<Vec<_>>(), "{case}");
        assert_eq!(rows(&mapped).iter().filter(|row| row.right.is_none()).count(), gone_count, "{case}");
        assert_eq!(mapped.difference_count(), gone_count, "{case}");
    }
}
/// Covers COMPARE-006: a result that cannot be mapped is dropped.
#[test]
fn mapped_when_the_buffer_does_not_know_the_version_should_return_none() {
    // Arrange
    let version = TextVersion::default().next();
    let text = TextSnapshot::new("a\nb", version);
    let comparison = TextComparison::try_new(&text, &text, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    let later = TextSnapshot::new("a\nb\nc", version.next());

    for (case, buffer) in [("an older text", TextBuffer::new("a")), ("a text whose history is lost", TextBuffer::from_snapshot(later))] {
        // Act
        let mapped = comparison.mapped(ComparedSide::Right, &buffer);

        // Assert
        assert_eq!(mapped, None, "{case}");
    }
}

/// Covers COMPARE-004 and COMPARE-006: lines that went no longer count as equal but for white space.
#[test]
fn hidden_line_count_when_mapped_should_not_count_lines_in_differences() {
    // Arrange
    let comparison = compare(" a\n b\n c", "a\nb\nc", WhiteSpaceAtEnds::Ignored);
    let mut buffer = TextBuffer::new("a\nb\nc");
    buffer.apply(&[TextEdit::delete(ByteOffset::new(2)..ByteOffset::new(4))]).expect("the range is in the text");

    // Act
    let mapped = comparison.mapped(ComparedSide::Right, &buffer).expect("the buffer knows the version");

    // Assert
    assert_eq!((comparison.hidden_line_count(), mapped.hidden_line_count()), (3, 2));
}

/// Edits of a text: where each begins, how many characters it takes, and what it puts there. The place counts from the start again where the text ends.
fn edits() -> impl Strategy<Value = Vec<(usize, usize, &'static str)>> {
    let replacement = prop::sample::select(vec!["", "x", "\n", "\r", "\r\n", "a\n", "\nb", "a\nb\nc", "é\n\n"]);
    prop::collection::vec((0_usize..64, 0_usize..8, replacement), 0..6)
}

/// Applies `edits` to `buffer` one after the other.
fn apply_all(buffer: &mut TextBuffer, edits: &[(usize, usize, &str)]) {
    for (place, count, replacement) in edits {
        let text = buffer.snapshot().to_text();
        let boundaries: Vec<usize> = text.char_indices().map(|(offset, _)| offset).chain([text.len()]).collect();
        let first = place % boundaries.len();
        let last = (first + count).min(boundaries.len() - 1);
        let range = ByteOffset::new(boundaries[first])..ByteOffset::new(boundaries[last]);
        buffer.apply(&[TextEdit::new(range, *replacement)]).expect("the range is between characters of the text");
    }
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

    /// Covers COMPARE-006: whatever was edited on either side, each line of both current texts is there once and in order, differences do not touch, no line is
    /// beside one that it was not beside or equal to but for the one line that an edit was in, and marks are inside their lines.
    #[test]
    fn mapped_when_given_any_edits_should_lose_no_line(left in texts(), right in texts(), left_edits in edits(), right_edits in edits()) {
        // Arrange
        let comparison = compare(&left, &right, WhiteSpaceAtEnds::Counted);
        let (mut left_buffer, mut right_buffer) = (TextBuffer::new(&left), TextBuffer::new(&right));
        apply_all(&mut left_buffer, &left_edits);
        apply_all(&mut right_buffer, &right_edits);

        // Act
        let mapped = comparison.mapped(ComparedSide::Right, &right_buffer).and_then(|mapped| mapped.mapped(ComparedSide::Left, &left_buffer));

        // Assert
        let mapped = mapped.expect("both buffers know the version");
        let (rows, differences) = (rows(&mapped), differences(&mapped));
        prop_assert_eq!(rows.len(), mapped.row_count());
        prop_assert!(differences.windows(2).all(|pair| pair[0].rows.end < pair[1].rows.start), "{:?}", differences);
        for (side, buffer) in [(ComparedSide::Left, &left_buffer), (ComparedSide::Right, &right_buffer)] {
            let snapshot = buffer.snapshot();
            let line_of = |row: &ComparedRow| match side { ComparedSide::Left => row.left, ComparedSide::Right => row.right };
            let lines: Vec<LineIndex> = rows.iter().filter_map(line_of).collect();
            prop_assert_eq!(&lines, &(0..snapshot.line_count()).map(LineIndex::new).collect::<Vec<_>>());
            prop_assert_eq!(mapped.changed_line_count(side), rows.iter().filter(|row| !row.is_equal && line_of(row).is_some()).count());
            for (index, row) in rows.iter().enumerate() {
                let Some(line) = line_of(row) else { continue };
                prop_assert_eq!(mapped.row_of(side, line), Some(index));
                let text = snapshot.line_text(line).expect("the line is in the text");
                let words = mapped.changed_words(side, line);
                prop_assert!(words.iter().all(|word| text.get(word.start.get()..word.end.get()).is_some_and(|word| !word.is_empty())), "{:?}", words);
                prop_assert!(words.windows(2).all(|pair| pair[0].end < pair[1].start), "{:?}", words);
            }
        }
        let edit_count = [&left_buffer, &right_buffer].map(|buffer| buffer.edits_since(TextVersion::default()).expect("the version is known").len());
        let is_other = |row: &&ComparedRow| row.is_equal && {
            let texts = (row.left.and_then(|line| left_buffer.snapshot().line_text(line).map(String::from)), row.right.and_then(|line| right_buffer.snapshot().line_text(line).map(String::from)));
            texts.0 != texts.1
        };
        prop_assert!(rows.iter().filter(is_other).count() <= edit_count.iter().sum::<usize>());
    }

    /// Covers COMPARE-053: with one text above the other each line has a row of its own, the removed lines of a difference before the added ones.
    #[test]
    fn joined_row_when_given_any_edits_should_put_removed_lines_before_added_ones(
        left in texts(), right in texts(), left_edits in edits(), right_edits in edits(),
    ) {
        // Arrange
        let comparison = compare(&left, &right, WhiteSpaceAtEnds::Counted);
        let (mut left_buffer, mut right_buffer) = (TextBuffer::new(&left), TextBuffer::new(&right));
        apply_all(&mut left_buffer, &left_edits);
        apply_all(&mut right_buffer, &right_edits);
        let on_the_right = comparison.mapped(ComparedSide::Right, &right_buffer).expect("the buffer knows the version");
        let mapped = on_the_right.mapped(ComparedSide::Left, &left_buffer).expect("the buffer knows the version");
        let equal_rows = rows(&mapped).into_iter().filter(|row| row.is_equal).count();

        // Act
        let joined: Vec<ComparedRow> = (0..mapped.joined_row_count()).filter_map(|index| mapped.joined_row(index)).collect();

        // Assert
        prop_assert_eq!(mapped.joined_row(mapped.joined_row_count()), None);
        prop_assert_eq!(joined.len(), equal_rows + mapped.changed_line_count(ComparedSide::Left) + mapped.changed_line_count(ComparedSide::Right));
        for (index, row) in joined.iter().enumerate() {
            prop_assert_eq!(row.is_equal, row.left.is_some() && row.right.is_some());
            for (side, line) in [(ComparedSide::Left, row.left), (ComparedSide::Right, row.right)] {
                prop_assert!(line.is_none_or(|line| mapped.joined_row_of(side, line) == Some(index)), "{:?} in {}", row, index);
            }
        }
        prop_assert!(!joined.windows(2).any(|pair| pair[0].left.is_none() && pair[1].right.is_none()), "{:?}", joined);
    }

    #[test]
    fn first_difference_with_lines_when_given_any_edits_should_be_the_first_that_has_some(
        left in texts(), right in texts(), left_edits in edits(), right_edits in edits(),
    ) {
        // Arrange
        let mut buffers = [&left, &right].map(|text| TextBuffer::new(text));
        let [left_text, right_text] = buffers.each_ref().map(TextBuffer::snapshot);
        let found = TextComparison::try_new(&left_text, &right_text, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops it");
        let [left_buffer, right_buffer] = &mut buffers;
        apply_all(left_buffer, &left_edits);
        apply_all(right_buffer, &right_edits);
        let on_the_left = found.mapped(ComparedSide::Left, left_buffer).expect("the buffer knows the version");
        let comparison = on_the_left.mapped(ComparedSide::Right, right_buffer).expect("the buffer knows the version");
        let all = differences(&comparison);

        for side in [ComparedSide::Left, ComparedSide::Right] {
            let has_lines = |difference: &TextDifference| match side {
                ComparedSide::Left => !difference.left_lines.is_empty(),
                ComparedSide::Right => !difference.right_lines.is_empty(),
            };
            for index in 0..=all.len() {
                // Act
                let first = comparison.first_difference_with_lines(side, index);

                // Assert
                prop_assert_eq!(first, (index..all.len()).find(|number| all.get(*number).is_some_and(has_lines)));
            }
        }
    }
}
