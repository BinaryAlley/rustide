//! Unit tests for [`OutputReading`].

use rustide_editor::{DisplayRow, Movement};
use rustide_workspace::{OutputEntry, OutputLimits, OutputSnapshot, OutputText};

use crate::{OutputPlace, OutputReading, OutputViewport};

/// Room for ten and a half rows of twenty columns.
const VIEWPORT: OutputViewport = OutputViewport { rows: 10.5, columns: 20 };

/// Returns an output that keeps at most `limit` lines and holds `count` lines, "line 0" and so on.
fn output_with(count: usize, limit: usize) -> OutputText {
    let output = OutputText::new(OutputLimits { maximum_line_count: limit, maximum_byte_count: usize::MAX });
    add_lines(&output, count);
    output
}

/// Adds `count` lines to `output`.
fn add_lines(output: &OutputText, count: usize) {
    output.append((0..count).map(|index| OutputEntry { text: format!("line {index}"), project_number: None, message: None }));
}

/// Returns the lines of `text`.
fn snapshot_of(text: &str) -> OutputSnapshot {
    let output = OutputText::new(OutputLimits::default());
    output.append([OutputEntry { text: text.to_owned(), project_number: None, message: None }]);
    output.snapshot()
}

/// Returns a reading of `snapshot` that has just begun.
fn reading_of(snapshot: &OutputSnapshot) -> OutputReading {
    OutputReading::default().caught_up(snapshot, VIEWPORT)
}

/// Returns the line and the byte of `place`.
fn pair(place: OutputPlace) -> (usize, usize) {
    (place.line, place.offset)
}

/// Covers OUTPUT-020: the last line ends at the bottom of the screen.
#[test]
fn scroll_when_the_end_is_followed_should_have_the_last_line_at_the_bottom() {
    // Arrange
    let snapshot = output_with(100, 1_000).snapshot();

    // Act
    let scroll = reading_of(&snapshot).scroll(&snapshot);

    // Assert
    assert_eq!((scroll.line, scroll.hidden_part), (89, 0.5));
    assert_eq!(reading_of(&snapshot).visible_lines(&snapshot), 89..100);
}

/// Covers OUTPUT-020 for a text that fits: there is nothing to scroll, whatever the wheel does.
#[test]
fn scroll_by_when_everything_fits_should_stay_at_the_start_and_go_on_following() {
    for count in [0, 1, 10] {
        // Arrange
        let snapshot = output_with(count, 1_000).snapshot();
        let mut reading = reading_of(&snapshot);

        for rows in [-3.0, 3.0] {
            // Act
            reading.scroll_by(rows, 0, &snapshot);

            // Assert
            let scroll = reading.scroll(&snapshot);
            assert_eq!((scroll.line, scroll.hidden_part, reading.is_following()), (0, 0.0, true), "{count} lines, scrolled by {rows}");
        }
    }
}

/// Covers OUTPUT-021: a click in a text that fits is kept when the wheel is turned up, which shows nothing new.
#[test]
fn scroll_by_when_going_up_in_a_text_that_fits_should_not_start_to_follow() {
    // Arrange
    let snapshot = output_with(5, 1_000).snapshot();
    let mut reading = reading_of(&snapshot);
    reading.place_caret(OutputPlace { line: 2, offset: 1 }, false, &snapshot);

    // Act
    reading.scroll_by(-1.0, 0, &snapshot);
    let after_going_up = reading.is_following();
    reading.scroll_by(1.0, 0, &snapshot);

    // Assert
    assert_eq!((after_going_up, reading.is_following()), (false, true));
    assert_eq!(pair(reading.caret(&snapshot)), (2, 1), "the wheel moved the caret");
}

/// Covers OUTPUT-030: an empty text has no line to put the caret in, and nothing that is done there stops the following.
#[test]
fn place_caret_when_there_are_no_lines_should_change_nothing() {
    // Arrange
    let snapshot = OutputSnapshot::default();
    let mut reading = reading_of(&snapshot);
    let before = reading;

    // Act
    reading.place_caret(OutputPlace::default(), false, &snapshot);
    reading.select_all(&snapshot);
    reading.select_word(OutputPlace::default(), &snapshot);
    reading.move_caret(Movement::Up, true, &snapshot);

    // Assert
    assert_eq!(reading, before);
    assert_eq!((pair(reading.caret(&snapshot)), reading.selection(&snapshot)), ((0, 0), None));
}

/// Covers OUTPUT-030: every movement, as in the editor.
#[test]
fn move_caret_when_called_should_go_where_the_editor_goes() {
    // Arrange
    let snapshot = snapshot_of("\tfirst line\ntwo\n\nlast one");
    let cases = [
        ((0, 0), Movement::Left, (0, 0)),
        ((0, 0), Movement::LineStart, (0, 1)),
        ((0, 1), Movement::LineStart, (0, 0)),
        ((0, 5), Movement::LineStart, (0, 1)),
        ((0, 1), Movement::WordRight, (0, 7)),
        ((0, 11), Movement::WordRight, (1, 0)),
        ((1, 0), Movement::WordLeft, (0, 11)),
        ((0, 11), Movement::WordLeft, (0, 7)),
        ((0, 11), Movement::Right, (1, 0)),
        ((1, 0), Movement::Left, (0, 11)),
        ((0, 1), Movement::Down, (1, 3)),
        ((0, 3), Movement::Up, (0, 3)),
        ((3, 2), Movement::Down, (3, 2)),
        ((3, 8), Movement::Right, (3, 8)),
        ((0, 1), Movement::PageDown(2), (2, 0)),
        ((0, 1), Movement::PageDown(50), (3, 4)),
        ((3, 2), Movement::PageUp(50), (0, 0)),
        ((3, 1), Movement::Row(DisplayRow::new(1)), (1, 1)),
        ((1, 1), Movement::LineEnd, (1, 3)),
        ((1, 1), Movement::DocumentStart, (0, 0)),
        ((1, 1), Movement::DocumentEnd, (3, 8)),
    ];

    for (start, movement, expected) in cases {
        let mut reading = reading_of(&snapshot);
        reading.place_caret(OutputPlace { line: start.0, offset: start.1 }, false, &snapshot);

        // Act
        reading.move_caret(movement, false, &snapshot);

        // Assert
        assert_eq!(pair(reading.caret(&snapshot)), expected, "{movement:?} from {start:?}");
        assert_eq!(reading.selection(&snapshot), None, "{movement:?} from {start:?}");
    }
}

/// Covers OUTPUT-030: up and down keep to the column that they started from, over lines that are shorter.
#[test]
fn move_caret_when_a_shorter_line_is_passed_should_return_to_the_column() {
    // Arrange
    let snapshot = snapshot_of("a longer line\nx\nanother line");
    let mut reading = reading_of(&snapshot);
    reading.place_caret(OutputPlace { line: 0, offset: 9 }, false, &snapshot);

    // Act
    reading.move_caret(Movement::Down, false, &snapshot);
    let on_the_short_line = pair(reading.caret(&snapshot));
    reading.move_caret(Movement::Down, false, &snapshot);

    // Assert
    assert_eq!((on_the_short_line, pair(reading.caret(&snapshot))), ((1, 1), (2, 9)));
}

/// Covers OUTPUT-030: without Shift, left and right end a selection at its sides.
#[test]
fn move_caret_when_text_is_selected_should_go_to_its_side() {
    for (movement, expected) in [(Movement::Left, (0, 2)), (Movement::Right, (1, 1))] {
        // Arrange
        let snapshot = snapshot_of("first\nsecond");
        let mut reading = reading_of(&snapshot);
        reading.place_caret(OutputPlace { line: 1, offset: 1 }, false, &snapshot);
        reading.place_caret(OutputPlace { line: 0, offset: 2 }, true, &snapshot);

        // Act
        reading.move_caret(movement, false, &snapshot);

        // Assert
        assert_eq!((pair(reading.caret(&snapshot)), reading.selection(&snapshot)), (expected, None), "{movement:?}");
    }
}

/// Covers OUTPUT-030 and OUTPUT-043: the caret comes into view along a long line too, and back.
#[test]
fn move_caret_when_the_line_is_long_should_scroll_along_it() {
    // Arrange
    let snapshot = snapshot_of(&"x".repeat(1_000));
    let mut reading = reading_of(&snapshot);
    reading.place_caret(OutputPlace::default(), false, &snapshot);

    // Act
    reading.move_caret(Movement::LineEnd, false, &snapshot);
    let at_the_end = reading.scroll(&snapshot).column;
    reading.move_caret(Movement::LineStart, false, &snapshot);

    // Assert
    assert_eq!((at_the_end, reading.scroll(&snapshot).column), (981, 0));
}

/// Covers OUTPUT-043: along the lines it scrolls no further than to the end of the longest one.
#[test]
fn scroll_by_when_it_goes_along_the_lines_should_stop_at_the_end_of_the_longest() {
    // Arrange
    let snapshot = snapshot_of(&format!("short\n{}", "x".repeat(50)));
    let mut reading = reading_of(&snapshot);

    // Act
    reading.scroll_by(0.0, 1_000, &snapshot);
    let furthest = reading.scroll(&snapshot).column;
    reading.scroll_to_column(7, &snapshot);
    let between = reading.scroll(&snapshot).column;
    reading.scroll_by(0.0, -1_000, &snapshot);

    // Assert
    assert_eq!((furthest, between, reading.scroll(&snapshot).column), (31, 7, 0));
    assert!(reading.is_following(), "scrolling along the lines does not leave the end");
}

/// Covers OUTPUT-030: a third click selects the line, and a double-click the word, also at the line's end.
#[test]
fn select_line_and_select_word_when_called_should_select_what_is_at_the_place() {
    // Arrange
    let snapshot = snapshot_of("one two\nthree");
    let place = OutputPlace { line: 0, offset: 7 };
    let (mut word, mut line) = (reading_of(&snapshot), reading_of(&snapshot));

    // Act
    word.select_word(place, &snapshot);
    line.select_line(place, &snapshot);

    // Assert
    let selected = |reading: &OutputReading| reading.selection(&snapshot).map(|(start, end)| (pair(start), pair(end)));
    assert_eq!((selected(&word), selected(&line)), (Some(((0, 4), (0, 7))), Some(((0, 0), (0, 7)))));
}

/// Covers OUTPUT-042: the caret, the first visible line and the opened line stay with their lines while older ones go, and once they are gone themselves, the
/// text is read from its start.
#[test]
fn caught_up_when_older_lines_were_removed_should_keep_everything_with_its_line() {
    // Arrange
    let output = output_with(100, 100);
    let before = output.snapshot();
    let mut reading = reading_of(&before);
    reading.place_caret(OutputPlace { line: 80, offset: 3 }, false, &before);
    reading.place_caret(OutputPlace { line: 82, offset: 4 }, true, &before);
    reading.scroll_to_row(79.5, &before);
    reading.open_line(81, &before);
    let seen = |snapshot: &OutputSnapshot| {
        let current = reading.caught_up(snapshot, VIEWPORT);
        let number = |line: usize| snapshot.number_of(line);
        let scroll = current.scroll(snapshot);
        let selection = current.selection(snapshot).map(|(start, end)| ((number(start.line), start.offset), (number(end.line), end.offset)));
        ((number(scroll.line), scroll.hidden_part), selection, current.opened_line(snapshot).map(number))
    };

    // Act
    add_lines(&output, 30);
    let after_some = seen(&output.snapshot());
    add_lines(&output, 500);
    let last = output.snapshot();

    // Assert
    assert_eq!(after_some, ((79, 0.5), Some(((80, 3), (82, 4))), Some(81)));
    let current = reading.caught_up(&last, VIEWPORT);
    assert_eq!((current.scroll(&last).line, pair(current.caret(&last)), current.opened_line(&last)), (0, (0, 0), None));
}

/// Covers OUTPUT-023: an output that was emptied is read from anew, also when it has as many lines again.
#[test]
fn caught_up_when_the_output_was_emptied_should_begin_anew() {
    // Arrange
    let output = output_with(100, 1_000);
    let before = output.snapshot();
    let mut reading = reading_of(&before);
    reading.select_all(&before);
    reading.open_line(3, &before);

    // Act
    drop(output.clear());
    add_lines(&output, 100);
    let after = output.snapshot();
    let current = reading.caught_up(&after, VIEWPORT);

    // Assert
    assert_eq!((current.is_following(), current.selection(&after), current.opened_line(&after)), (true, None, None));
}

/// Covers OUTPUT-042: the line that says how many lines are missing can have the caret like any other, also while the number in it changes.
#[test]
fn caret_when_it_is_in_the_line_about_missing_lines_should_stay_there() {
    // Arrange
    let output = output_with(150, 100);
    let before = output.snapshot();
    let mut reading = reading_of(&before);
    reading.place_caret(OutputPlace { line: 0, offset: 5 }, false, &before);

    // Act
    let place = reading.caret(&before);
    add_lines(&output, 100);
    let after = output.snapshot();

    // Assert
    assert_eq!(pair(place), (0, 5));
    assert_eq!(reading.caught_up(&after, VIEWPORT).caret(&after).line, 0);
}

/// Covers OUTPUT-064: how far the text scrolls along its lines goes by the widest of all, also while that one is not on the screen, so scrolling up and down
/// changes nothing. Once it is gone, the widest one left counts.
#[test]
fn last_column_when_the_widest_line_is_not_visible_should_go_by_it_all_the_same() {
    // Arrange
    let output = output_with(0, 200);
    output.append([OutputEntry { text: "x".repeat(150), project_number: None, message: None }]);
    add_lines(&output, 100);
    let snapshot = output.snapshot();
    let mut reading = reading_of(&snapshot);

    // Act
    let mut seen = vec![reading.last_column(&snapshot)];
    for rows in [-5.0, -50.0, -1_000.0, 30.0, 1_000.0] {
        reading.scroll_by(rows, 0, &snapshot);
        seen.push(reading.last_column(&snapshot));
    }
    reading.scroll_by(0.0, 1_000, &snapshot);
    let furthest = reading.scroll(&snapshot).column;
    reading.scroll_by(0.0, -1_000, &snapshot);
    add_lines(&output, 400);
    let later = output.snapshot();
    let after = reading.caught_up(&later, VIEWPORT).last_column(&later);

    // Assert
    assert_eq!((seen, furthest), (vec![131; 6], 131), "the end of the line of 150 columns is at the right of 20 columns, after one for the caret");
    assert!(after < 131, "the line is gone, but {after} is the last column");
}

/// Covers QUICKFIND-036: what is shown on purpose ends following, also when it is the end of the text, and lines that come then move nothing.
#[test]
fn show_from_when_the_end_was_followed_should_stay_at_the_place() {
    for (row, expected) in [(5.0, 5), (500.0, 89)] {
        // Arrange
        let output = output_with(100, 1_000);
        let snapshot = output.snapshot();
        let mut reading = reading_of(&snapshot);

        // Act
        reading.show_from((row, 0.0), &snapshot);

        // Assert
        add_lines(&output, 10);
        let later = output.snapshot();
        assert!(!reading.is_following(), "row {row}");
        assert_eq!(reading.caught_up(&later, VIEWPORT).scroll(&later).line, expected, "row {row}");
    }
}

/// Covers QUICKFIND-036: a reading is about the lines of an output until that is emptied.
#[test]
fn is_of_when_the_output_is_emptied_should_end() {
    // Arrange
    let output = output_with(3, 1_000);
    let reading = reading_of(&output.snapshot());
    add_lines(&output, 1);
    let later = output.snapshot();

    // Act
    output.clear();

    // Assert
    assert_eq!([&later, &output.snapshot()].map(|snapshot| reading.is_of(snapshot)), [true, false]);
}
