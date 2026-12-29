//! Unit tests for [`ExpressionFailure`] (specs/debugger/reading-expressions.md; what the pinned debugger says).

use std::time::Duration;

use crate::ExpressionFailure;

/// How long the debugger took for the answers of these tests that say nothing of time.
const QUICK: Duration = Duration::from_millis(5);

/// Covers EXPREAD-002 and EXPREAD-014: codes, empty words and names from inside of the debugger never reach the user, and no word that repeats what was sent.
#[test]
fn of_refusal_when_the_words_say_nothing_to_a_user_should_have_a_sentence_of_its_own() {
    // Arrange
    let cases = [
        ("", ExpressionFailure::NotEvaluable),
        (" \r\n", ExpressionFailure::NotEvaluable),
        ("error: 0x80070057", ExpressionFailure::NotEvaluable),
        ("error: 0x80004005", ExpressionFailure::NotEvaluable),
        ("NetCoreDbg.Evaluation+SyntaxKindNotImplementedException: CastExpression not implemented!", ExpressionFailure::NotEvaluable),
        ("error: Parameter not implemented!", ExpressionFailure::NotEvaluable),
        ("System.InsufficientExecutionStackException: Insufficient stack to continue", ExpressionFailure::NotEvaluable),
        ("error: The name 'wombat.get_Length' does not exist in the current context", ExpressionFailure::NotReadable),
        ("error: 'wombat.Count' cannot be assigned to", ExpressionFailure::NotSet),
        ("The function evaluation requires all threads to run.", ExpressionFailure::NeedsOtherThreads),
        (
            "This expression causes side effects and will not be evaluated. The operation failed because the thread is in native code.",
            ExpressionFailure::ThreadInSystem,
        ),
    ];

    for (words, expected) in cases {
        // Act
        let failure = ExpressionFailure::of_refusal(words, QUICK);

        // Assert
        assert_eq!(failure, expected, "{words}");
        let sentence = failure.sentence();
        assert!(sentence.ends_with('.') && !sentence.contains("0x") && !sentence.contains("wombat") && !sentence.contains("NetCoreDbg"), "{sentence}");
    }
}

/// Covers VARIABLES-087 and VARIABLES-120: a window can tell an evaluation that took too long, and one that has left the session unusable, from every other. A
/// property that never ends is told by the pinned debugger as a name that does not exist, but only after its limit.
#[test]
fn of_refusal_when_the_evaluation_took_too_long_should_have_a_kind_of_its_own() {
    // Arrange
    let unknown_name = "error: The name 'Slowness.EndlessProperty' does not exist in the current context";
    let lost = "Evaluation timed out, but function evaluation can't be completed or aborted. Debuggee have inconsistent state now.";
    let cases = [
        ("Evaluation timed out.", QUICK, ExpressionFailure::TimedOut),
        ("error: Evaluation timed out.", QUICK, ExpressionFailure::TimedOut),
        (unknown_name, Duration::from_millis(5_700), ExpressionFailure::TimedOut),
        (lost, Duration::from_millis(10_700), ExpressionFailure::SessionBroken),
    ];

    for (words, elapsed, expected) in cases {
        // Act
        let failure = ExpressionFailure::of_refusal(words, elapsed);

        // Assert
        assert_eq!(failure, expected, "{words}");
    }
    assert_ne!(ExpressionFailure::TimedOut.sentence(), ExpressionFailure::SessionBroken.sentence());
}

/// Covers EXPREAD-013 and DEBUGRUN-151: what says something is kept, in one line.
#[test]
fn of_refusal_when_the_words_are_of_use_should_keep_them_in_one_line() {
    // Arrange
    let cases = [
        ("error: Attempted to divide by zero.", "Attempted to divide by zero."),
        ("error CS0019: Operator '+' cannot be applied\r\nto these\n", "error CS0019: Operator '+' cannot be applied to these"),
        ("Not sent to the debugger: the expression has a NUL character.", "Not sent to the debugger: the expression has a NUL character."),
    ];

    for (words, expected) in cases {
        // Act
        let failure = ExpressionFailure::of_refusal(words, QUICK);

        // Assert
        assert_eq!(failure.sentence(), expected);
    }
}

/// Covers EXPREAD-013: an exception shows its type and its message, whatever its lines are.
#[test]
fn sentence_when_something_was_thrown_should_have_the_type_and_the_message() {
    // Arrange
    let threw = |message: Option<&str>| ExpressionFailure::Threw { type_name: "Shop.App.Failure".to_owned(), message: message.map(str::to_owned) };

    // Act
    let sentences = [threw(Some("no\npears")), threw(Some("")), threw(None)].map(|failure| failure.sentence());

    // Assert
    assert_eq!(sentences, ["Shop.App.Failure: no pears", "Shop.App.Failure", "Shop.App.Failure"]);
}
