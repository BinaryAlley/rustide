//! Unit tests for the split editor's names and numbers.

use crate::split_editor::{SplitPane, parse_share, share_number};

/// Covers SPLIT-020 and SPLIT-021: the panes are called upper and lower.
#[test]
fn named_when_given_the_name_of_a_pane_should_return_that_pane_and_nothing_for_other_words() {
    // Act
    let named = ["upper", "lower", "Upper", "middle", ""].map(SplitPane::named);

    // Assert
    assert_eq!(named, [Some(SplitPane::Upper), Some(SplitPane::Lower), None, None, None]);
    assert_eq!([SplitPane::Upper.name(), SplitPane::Lower.name()], ["upper", "lower"]);
}

/// Covers SPLIT-035 and SPLIT-036: the panes of a split side by side are called left and right.
#[test]
fn named_when_given_left_or_right_should_return_the_pane_of_that_side() {
    // Act
    let named = ["left", "right"].map(SplitPane::named);

    // Assert
    assert_eq!(named, [Some(SplitPane::Left), Some(SplitPane::Right)]);
    assert_eq!([SplitPane::Left.name(), SplitPane::Right.name()], ["left", "right"]);
}

/// Covers SPLIT-014: with two panes, the other pane of each is the one that is left.
#[test]
fn other_when_called_should_return_the_pane_on_the_other_side_of_the_divider() {
    // Act
    let others = [SplitPane::Upper.other(), SplitPane::Lower.other()];

    // Assert
    assert_eq!(others, [SplitPane::Lower, SplitPane::Upper]);
}

/// Covers SPLIT-020: a share is a number above 0 and below 1.
#[test]
fn parse_share_when_the_text_is_a_number_between_0_and_1_should_return_it() {
    let cases = [("0.5", 0.5), (" 0.25 ", 0.25), ("0.001", 0.001), ("0.999", 0.999), ("5e-1", 0.5), (".75", 0.75)];

    for (text, expected) in cases {
        // Act
        let share = parse_share(text);

        // Assert
        assert_eq!(share.map(f32::to_bits), Ok(f32::to_bits(expected)), "case: {text}");
    }
}

/// Covers SPLIT-020: every other text is refused, with a message that says what a share is.
#[test]
fn parse_share_when_the_text_is_no_number_between_0_and_1_should_say_what_a_share_is() {
    for text in ["0", "1", "-0.5", "1.5", "NaN", "inf", "-inf", "", "half", "0,5", "50%"] {
        // Act
        let share = parse_share(text);

        // Assert
        let message = share.expect_err("the text is no share");
        assert!(message.contains("above 0 and below 1") && message.contains(text), "case: {text}: {message}");
    }
}

/// Covers SPLIT-021: the state shows a share as it was given, without the digits that come from how it is stored.
#[test]
fn share_number_when_given_a_share_should_return_the_number_as_it_is_written() {
    let cases = [(0.5, 0.5), (0.3, 0.3), (0.1, 0.1), (0.125, 0.125), (0.999, 0.999)];

    for (share, expected) in cases {
        // Act
        let number = share_number(share);

        // Assert
        assert_eq!(number.to_bits(), f64::to_bits(expected), "case: {share}");
    }
}
