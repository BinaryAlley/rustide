//! Unit tests for the share that a splitter gives to what is before it.

use rustide_commands::CommandArguments;

use super::{share_argument, share_argument_from, share_number};

#[test]
fn share_argument_when_it_is_a_number_should_return_it_within_the_limits() {
    let cases = [("inside", "0.4", 0.4_f32), ("below the least", "0", 0.05), ("negative", "-3", 0.05), ("above the most", "7.5", 0.95)];
    for (case, text, expected) in cases {
        // Act
        let share = share_argument(&CommandArguments::default().with("share", text));

        // Assert
        assert!(share.as_ref().is_ok_and(|share| (share - expected).abs() < f32::EPSILON), "case: {case}: {share:?}");
    }
}

/// Covers DOCK-019: the share of a pane can be smaller than that of a part of a window, and what is asked for names the limits that count.
#[test]
fn share_argument_from_when_given_a_least_share_should_keep_that_on_either_side() {
    // Arrange
    let with = |text: &str| CommandArguments::default().with("share", text);

    // Act
    let shares = ["0.02", "0", "1"].map(|text| share_argument_from(&with(text), 0.001));
    let wrong = share_argument_from(&with("wide"), 0.001);

    // Assert
    assert_eq!(shares, [Ok(0.02), Ok(0.001), Ok(0.999)]);
    assert!(wrong.as_ref().is_err_and(|message| message.contains("0.001") && message.contains("0.999")), "{wrong:?}");
}

#[test]
fn share_argument_when_it_is_no_number_should_say_what_is_needed() {
    let with = |text: &str| CommandArguments::default().with("share", text);
    for arguments in [CommandArguments::default(), with(""), with("half"), with("NaN"), with("inf")] {
        // Act
        let share = share_argument(&arguments);

        // Assert
        assert!(share.as_ref().is_err_and(|message| message.contains("share")), "{arguments:?}: {share:?}");
    }
}

#[test]
fn share_number_when_called_should_return_the_number_as_it_is_written() {
    // Act
    let numbers = [0.77_f32, 0.05, 1.0].map(|share| share_number(share).to_string());

    // Assert
    assert_eq!(numbers, ["0.77", "0.05", "1"]);
}
