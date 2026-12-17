//! Unit tests for the caret navigation functions.

use rustide_text::{ByteOffset, LineIndex, TextSnapshot, TextVersion};

use crate::caret_navigation::{first_non_space, next_boundary, offset_at_visual_column, previous_boundary, visual_column, word_around, word_left, word_right};

/// Returns a snapshot of `text`.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

#[test]
fn previous_and_next_boundary_when_crossing_a_crlf_should_step_over_both_characters() {
    // Arrange
    let text = snapshot("a\r\n\u{e9}");

    // Act
    let steps = (next_boundary(&text, ByteOffset::new(1)), previous_boundary(&text, ByteOffset::new(3)), next_boundary(&text, ByteOffset::new(3)));

    // Assert
    assert_eq!(steps, (ByteOffset::new(3), ByteOffset::new(1), ByteOffset::new(5)));
    assert_eq!((previous_boundary(&text, ByteOffset::new(0)), next_boundary(&text, ByteOffset::new(5))), (ByteOffset::new(0), ByteOffset::new(5)));
}

#[test]
fn word_right_when_called_should_stop_at_the_start_of_each_word() {
    // Arrange
    let text = snapshot("var x = call(one);\nnext");
    let mut offset = ByteOffset::new(0);
    let mut stops = Vec::new();

    // Act
    for _ in 0..9 {
        offset = word_right(&text, offset);
        stops.push(offset.get());
    }

    // Assert
    assert_eq!(stops, [4, 6, 8, 12, 13, 16, 18, 19, 23]);
}

#[test]
fn word_left_when_called_should_stop_at_the_start_of_each_word() {
    // Arrange
    let text = snapshot("var x = call(one);\nnext");
    let mut offset = text.length();
    let mut stops = Vec::new();

    // Act
    for _ in 0..8 {
        offset = word_left(&text, offset);
        stops.push(offset.get());
    }

    // Assert
    assert_eq!(stops, [19, 18, 16, 13, 12, 8, 6, 4]);
}

#[test]
fn word_around_when_called_should_select_the_run_under_the_offset() {
    // Arrange
    let text = snapshot("call(first_name);\n");
    let cases = [(7, (5, 15)), (5, (5, 15)), (15, (15, 17)), (2, (0, 4)), (17, (15, 17))];

    for (offset, (start, end)) in cases {
        // Act
        let word = word_around(&text, ByteOffset::new(offset));

        // Assert
        assert_eq!(word, (ByteOffset::new(start), ByteOffset::new(end)), "offset: {offset}");
    }
}

#[test]
fn first_non_space_when_lines_differ_should_skip_their_indentation() {
    // Arrange
    let text = snapshot("    code\n\t\tx\n   \nplain");

    // Act
    let firsts: Vec<usize> = (0..4).map(|line| first_non_space(&text, LineIndex::new(line)).get()).collect();

    // Assert
    assert_eq!(firsts, [4, 11, 16, 17]);
}

#[test]
fn visual_column_and_offset_at_visual_column_when_tabs_are_present_should_expand_them_to_tab_stops() {
    // Arrange
    let text = snapshot("a\tb\n\u{e9}cd");

    // Act
    let columns: Vec<usize> = [0, 1, 2, 3].map(|offset| visual_column(&text, ByteOffset::new(offset), 4)).to_vec();
    let offsets: Vec<usize> = [0, 1, 2, 3, 4, 9].map(|column| offset_at_visual_column(&text, LineIndex::new(0), column, 4).get()).to_vec();
    let second_line = offset_at_visual_column(&text, LineIndex::new(1), 2, 4);

    // Assert
    assert_eq!(columns, [0, 1, 4, 5]);
    assert_eq!(offsets, [0, 1, 1, 2, 2, 3]);
    assert_eq!(second_line, ByteOffset::new(7));
}
