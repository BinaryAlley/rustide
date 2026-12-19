//! Unit tests for [`RowHighlight`].

use super::RowHighlight;

/// Presses `keys` in a list of `row_count` rows of which those in `left_out` cannot be highlighted.
fn press_all(highlight: &mut RowHighlight, keys: &[&str], row_count: usize, left_out: &[usize]) {
    for key in keys {
        highlight.press(key, row_count, |row| !left_out.contains(&row));
    }
}

#[test]
fn press_when_rows_cannot_be_highlighted_should_pass_over_them_and_stop_at_the_ends() {
    // Arrange
    let cases: [(&[&str], Option<usize>, Option<usize>); 8] = [
        (&[], None, None),
        (&["down"], None, Some(1)),
        (&["down", "down"], None, Some(4)),
        (&["down", "down", "down", "down"], None, Some(5)),
        (&["up"], None, Some(5)),
        (&["up", "up", "up", "up"], None, Some(1)),
        (&["down"], Some(1), Some(4)),
        (&["up"], Some(1), Some(1)),
    ];

    for (keys, start, expected) in cases {
        // Act
        let mut highlight = RowHighlight::starting_at(start);
        press_all(&mut highlight, keys, 6, &[0, 2, 3]);

        // Assert
        assert_eq!(highlight.row(), expected, "{keys:?} from {start:?}");
    }
}

#[test]
fn press_when_there_is_no_row_to_go_to_should_take_the_key_and_highlight_nothing() {
    for (row_count, left_out) in [(0, [].as_slice()), (2, &[0, 1])] {
        for key in ["up", "down"] {
            // Arrange
            let mut highlight = RowHighlight::default();

            // Act
            let is_taken = highlight.press(key, row_count, |row| !left_out.contains(&row));

            // Assert
            assert_eq!((is_taken, highlight.row()), (true, None), "{key}, {row_count} rows");
        }
    }
}

#[test]
fn press_when_another_key_is_pressed_should_leave_it_to_others() {
    // Arrange
    let mut highlight = RowHighlight::starting_at(Some(1));

    for key in ["enter", "left", "home", "d", ""] {
        // Act
        let is_taken = highlight.press(key, 3, |_| true);

        // Assert
        assert_eq!((is_taken, highlight.row()), (false, Some(1)), "{key}");
    }
}

#[test]
fn point_to_when_the_pointer_and_the_keys_take_turns_should_follow_the_last_of_them() {
    // Arrange
    let mut highlight = RowHighlight::default();
    let look = |seen: &RowHighlight| (seen.row(), seen.follows_pointer(), seen.is_of_keys(3));

    // Act
    highlight.point_to(2, true);
    let under_pointer = look(&highlight);
    press_all(&mut highlight, &["down"], 5, &[]);
    let after_key = look(&highlight);
    highlight.point_to(2, false);
    let after_leaving = look(&highlight);
    highlight.point_to(0, true);
    highlight.point_to(2, false);
    let on_another_row = look(&highlight);
    highlight.point_to(0, false);
    let outside = look(&highlight);

    // Assert
    assert_eq!(under_pointer, (Some(2), true, false));
    assert_eq!(after_key, (Some(3), false, true));
    assert_eq!(after_leaving, (Some(3), false, true), "the keys' highlight stays");
    assert_eq!(on_another_row, (Some(0), true, false));
    assert_eq!(outside, (None, true, false));
}
