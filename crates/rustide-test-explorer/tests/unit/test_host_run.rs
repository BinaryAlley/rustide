//! Unit tests for [`TestHostEvent::next_batch`]: how much of what a host said is taken over together.

use std::iter;

use gpui::TestAppContext;

use super::{MAXIMUM_BATCH_LENGTH, TestHostEnding, TestHostEvent};

/// Returns the lengths of the batches in which `events` are taken over that all wait already, up to and with the first empty one.
fn batch_lengths(events: Vec<TestHostEvent>) -> Vec<usize> {
    let (saying, said) = async_channel::unbounded();
    let is_each_said = events.into_iter().all(|event| saying.try_send(event).is_ok());
    drop(saying);
    let (counting, counted) = async_channel::unbounded();
    let context = TestAppContext::single();
    let taking = context.executor().spawn(async move {
        loop {
            let length = TestHostEvent::next_batch(&said).await.len();
            if counting.try_send(length).is_err() || length == 0 {
                return;
            }
        }
    });
    context.run_until_parked();
    drop(taking);
    let lengths = iter::from_fn(|| counted.try_recv().ok()).collect();
    if is_each_said { lengths } else { Vec::new() }
}

/// Returns something that a host said.
fn output() -> TestHostEvent {
    TestHostEvent::Outputs { warning_count: 1, error_count: 0 }
}

/// Covers AGENTS.md rule 24: what waits is taken over together, up to a limit, so that no host keeps the user interface thread, and never more than what the
/// host said before its end.
#[test]
fn next_batch_when_events_wait_should_return_them_together_up_to_the_limit_and_the_end() {
    // Arrange
    let many = |count: usize| (0..count).map(|_| output()).collect::<Vec<TestHostEvent>>();
    let ended = || TestHostEvent::Ended(TestHostEnding::Cancelled);
    let cases = [
        ("nothing", many(0), vec![0]),
        ("one", many(1), vec![1, 0]),
        ("as many as fit", many(MAXIMUM_BATCH_LENGTH), vec![MAXIMUM_BATCH_LENGTH, 0]),
        ("one too many", many(MAXIMUM_BATCH_LENGTH + 1), vec![MAXIMUM_BATCH_LENGTH, 1, 0]),
        ("the end among them", vec![output(), ended(), output()], vec![2, 1, 0]),
    ];

    for (case, events, expected) in cases {
        // Act
        let lengths = batch_lengths(events);

        // Assert
        assert_eq!(lengths, expected, "{case}");
    }
}
