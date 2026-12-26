//! Unit tests for [`HostConversation`].

use super::HostConversation;
use crate::{ConsoleError, MAXIMUM_MESSAGE_LENGTH, MessageToConsoleHost};

/// The answer to the greeting.
const WELCOME: &str = "{\"type\":\"welcome\",\"version\":1,\"title\":\"Zoë\"}\n";

/// The news that the program runs.
const RUNNING: &str = "{\"type\":\"running\",\"processId\":4711}\n";

/// The news that the program has ended.
const ENDED: &str = "{\"type\":\"ended\",\"exitCode\":3,\"closes\":false}\n";

/// Returns the message that [`WELCOME`] is.
fn welcome() -> MessageToConsoleHost {
    MessageToConsoleHost::Welcome { version: 1, title: "Zoë".to_owned() }
}

/// Covers DEBUGRUN-147: the bytes tell the same wherever they are cut, also in the middle of a character, and `running` can be missing.
#[test]
fn receive_when_the_order_is_kept_should_tell_the_same_however_the_bytes_are_cut() {
    let (running, ended) = (MessageToConsoleHost::Running { process_id: 4711 }, MessageToConsoleHost::Ended { exit_code: Some(3), closes: false });
    let cases = [([WELCOME, RUNNING, ENDED].concat(), vec![welcome(), running, ended.clone()]), ([WELCOME, ENDED].concat(), vec![welcome(), ended])];
    for (text, expected) in cases {
        for piece_length in [1, 2, 7, text.len()] {
            // Arrange
            let mut conversation = HostConversation::default();

            // Act
            let received: Result<Vec<_>, _> = text.as_bytes().chunks(piece_length).map(|piece| conversation.receive(piece)).collect();
            let end = conversation.finish();

            // Assert
            let messages: Vec<MessageToConsoleHost> = received.expect("everything is in order").into_iter().flatten().collect();
            assert_eq!(messages, expected, "pieces of {piece_length}");
            assert_eq!(end, Ok(()), "pieces of {piece_length}");
        }
    }
}

/// Covers DEBUGRUN-148: what is wrong is refused, whether it comes together with what was said before or alone, and so is everything after it.
#[test]
fn receive_when_a_rule_is_broken_should_refuse_it_and_everything_after_it() {
    let other_version = WELCOME.replace(":1,", ":2,");
    let too_long = "x".repeat(MAXIMUM_MESSAGE_LENGTH + 1);
    for (before, wrong, expected) in [
        ("", RUNNING, ConsoleError::UnexpectedMessage),
        ("", ENDED, ConsoleError::UnexpectedMessage),
        ("", other_version.as_str(), ConsoleError::WrongVersion { version: 2 }),
        ("", too_long.as_str(), ConsoleError::TooLong { limit: MAXIMUM_MESSAGE_LENGTH }),
        (WELCOME, WELCOME, ConsoleError::UnexpectedMessage),
        (WELCOME, "\n", ConsoleError::InvalidMessage),
        (&[WELCOME, RUNNING].concat(), RUNNING, ConsoleError::UnexpectedMessage),
        (&[WELCOME, ENDED].concat(), RUNNING, ConsoleError::UnexpectedMessage),
        (&[WELCOME, ENDED].concat(), ENDED, ConsoleError::UnexpectedMessage),
    ] {
        // Arrange
        let (mut together, mut apart) = (HostConversation::default(), HostConversation::default());
        let is_before_taken = apart.receive(before.as_bytes()).is_ok();

        // Act
        let answers = [together.receive([before, wrong].concat().as_bytes()), apart.receive(wrong.as_bytes()), apart.receive(WELCOME.as_bytes())];
        let ends = [together.finish(), apart.finish()];

        // Assert
        assert!(is_before_taken, "{before}");
        assert!(answers.iter().all(|answer| answer.as_ref() == Err(&expected)), "{expected:?}: {answers:?}");
        assert!(ends.iter().all(|end| end.as_ref() == Err(&expected)), "{expected:?}: {ends:?}");
    }
}

/// Covers DEBUGRUN-148: the longest message that there may be is read, and an end of the connection in the middle of a line is wrong.
#[test]
fn finish_when_a_line_has_not_ended_should_say_that_it_was_cut_off() {
    // Arrange
    let mut conversation = HostConversation::default();

    // Act
    let received = conversation.receive(" ".repeat(MAXIMUM_MESSAGE_LENGTH).as_bytes());

    // Assert
    assert_eq!(received, Ok(Vec::new()));
    assert_eq!(conversation.finish(), Err(ConsoleError::CutOff));
}
