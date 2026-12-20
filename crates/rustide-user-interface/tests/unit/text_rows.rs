//! Unit tests for [`TextRows`].

use super::{LONGEST_ROW, ROWS_AT_ONCE, TextRows};

/// Returns how many bytes of `line` fit in a row of `width` characters: whole words, or a part of a word that is longer than the row. Spaces go over its end.
fn words_in(width: usize) -> impl Fn(&str) -> usize {
    move |line| {
        let mut word_start = 0;
        for (column, (offset, character)) in line.char_indices().enumerate() {
            let is_after_space = line.get(..offset).is_some_and(|before| before.ends_with(' '));
            if character != ' ' && is_after_space {
                word_start = offset;
            }
            if character != ' ' && column >= width {
                return if word_start > 0 { word_start } else { offset };
            }
        }
        line.len()
    }
}

/// Returns the text of each of `rows` in `text`.
fn texts<'a>(rows: &TextRows, text: &'a str) -> Vec<&'a str> {
    (0..rows.count()).map(|row| text.get(rows.range(row, text)).expect("a row is a part of the text")).collect()
}

#[test]
fn of_when_lines_wrap_should_have_a_row_for_each_line_and_part() {
    let cases: [(&str, &[&str]); 7] = [
        ("", &[""]),
        ("\n", &["", ""]),
        ("one\n\ntwo\n", &["one", "", "two", ""]),
        ("one two three", &["one ", "two ", "three"]),
        ("abcdefghijk", &["abcde", "fghij", "k"]),
        ("abcde", &["abcde"]),
        ("abcde\nf", &["abcde", "f"]),
    ];
    for (text, expected) in cases {
        // Act
        let rows = TextRows::of(text, words_in(5));

        // Assert
        assert_eq!(texts(&rows, text), expected, "text: {text:?}");
    }
}

#[test]
fn of_when_a_line_never_ends_a_row_should_divide_it_between_characters() {
    // Arrange
    let text = "\u{e9}".repeat(LONGEST_ROW);

    // Act
    let rows = TextRows::of(&format!("a{text}"), str::len);

    // Assert
    assert!(rows.count() > 1, "{} rows", rows.count());
    assert_eq!(texts(&rows, &format!("a{text}")).concat(), format!("a{text}"));
}

#[test]
fn fits_when_asked_should_agree_with_the_number_of_rows() {
    for text in ["", "one", "one\ntwo", "one two three", "one\ntwo\n"] {
        let count = TextRows::of(text, words_in(5)).count();
        for allowed in 1..6 {
            // Act
            let fits = TextRows::fits(text, allowed, words_in(5));

            // Assert
            assert_eq!(fits, count <= allowed, "{count} rows in {allowed}, text: {text:?}");
        }
    }
}

#[test]
fn row_of_and_goes_on_when_called_should_tell_a_wrapped_row_from_a_line() {
    // Arrange
    let text = "one two\nsix";
    let rows = TextRows::of(text, words_in(5));

    // Act
    let found = [0, 3, 4, 7, 8, 11].map(|offset| rows.row_of(offset));
    let goes_on = [0, 1, 2].map(|row| rows.goes_on(row, text));

    // Assert
    assert_eq!(found, [0, 0, 1, 1, 2, 2]);
    assert_eq!(goes_on, [true, false, false]);
}

#[test]
fn follow_change_when_the_text_changes_should_have_the_same_rows_as_a_new_text() {
    // Arrange
    let mut text = "one two three\nfour abcdefghijklm\n\nfive six\n".repeat(3);
    let mut rows = TextRows::of(&text, words_in(7));
    let pieces = ["", "x", " ", "\n", "a b", "longerword", "\n\n", "  two\nlines  "];

    for step in 0..2_000_usize {
        // Every step changes another place: the numbers have no common factor with the lengths that occur.
        let start = (step * 7_919) % (text.len() + 1);
        let end = (start + (step * 31) % 9).min(text.len());
        let inserted = pieces[(step * 13) % pieces.len()];

        // Act
        text.replace_range(start..end, inserted);
        rows.follow_change(&text, start, (end - start, inserted.len()), words_in(7));

        // Assert
        assert_eq!(rows, TextRows::of(&text, words_in(7)), "step {step}: {inserted:?} in place of {start}..{end} of {text:?}");
    }
}

#[test]
fn check_more_when_changes_moved_every_row_should_end_with_the_same_rows_as_a_new_text() {
    // Arrange
    let width = 7;
    let letters = "x".repeat(width * ROWS_AT_ONCE * 3);
    let mut text = format!("{letters}\nsome words\n{letters}");
    let mut rows = TextRows::of(&text, words_in(width));
    // What comes before a change is right at once, unless an earlier change left it for later, as before those in the second half.
    let changes = [(0, 0, "a"), (letters.len() / 2, 1, ""), (0, 0, "b"), (text.len() - 5, 0, "cd"), (letters.len() - 3, 9, "\n"), (4, 0, "e f")];

    for (start, removed, inserted) in changes {
        let mut worked_out = 0;
        text.replace_range(start..start + removed, inserted);

        // Act
        rows.follow_change(&text, start, (removed, inserted.len()), |line| {
            worked_out += 1;
            words_in(width)(line)
        });

        // Assert
        assert!(worked_out <= ROWS_AT_ONCE + 10, "{worked_out} rows after the change at {start}");
        assert_eq!(texts(&rows, &text).concat(), text.replace('\n', ""), "the rows have all the text, at {start}");
        assert!(texts(&rows, &text).iter().all(|row| row.len() <= width + 1), "no row is too long, at {start}");
        let right_row = TextRows::of(&text, words_in(width)).row_of(start);
        let furthest_off = if start <= letters.len() / 2 { 0 } else { changes.len() };
        assert!(rows.row_of(start).abs_diff(right_row) <= furthest_off, "{} instead of {right_row}, at {start}", rows.row_of(start));
    }
    let mut frames = 0;
    while frames < 100 && !rows.is_checked() {
        rows.check_more(&text, words_in(width));
        frames += 1;
    }
    assert!((3..10).contains(&frames), "{frames} frames");
    assert_eq!(rows, TextRows::of(&text, words_in(width)));
}

#[test]
fn follow_change_when_the_text_is_long_should_work_out_only_the_rows_around_the_change() {
    // Arrange
    let mut text = "word ".repeat(20_000);
    let mut rows = TextRows::of(&text, words_in(40));
    let count = rows.count();

    for start in [0, text.len() / 2, text.len()] {
        let mut worked_out = 0;
        text.insert(start, 'x');

        // Act
        rows.follow_change(&text, start, (0, 1), |line| {
            worked_out += 1;
            words_in(40)(line)
        });

        // Assert
        assert!(worked_out < count / 10, "{worked_out} of {count} rows, at {start}");
    }
}
