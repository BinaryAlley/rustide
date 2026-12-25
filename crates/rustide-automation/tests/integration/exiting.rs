//! Integration tests for answers that are on their way to an agent when Rustide exits (EXITING-020).

use std::time::Duration;

use gpui::TestAppContext;
use rustide_automation::{AutomationClient, fixtures::FakeAutomationClient, start_automation};
use rustide_user_interface::{ExitProgress, exit_progress, exit_rustide, exit_works, fixtures::with_mcp_on};

/// Exits Rustide and returns how far that is once everything has settled. No time passes.
fn exit(context: &TestAppContext) -> ExitProgress {
    context.update(exit_rustide);
    context.run_until_parked();
    context.read(exit_progress)
}

/// Covers EXITING-020: an answer gets out before the connection ends, on every connection.
#[test]
fn begin_exchange_when_rustide_exits_should_keep_it_until_every_answer_is_passed_on() {
    // Arrange
    let context = TestAppContext::single();
    let (client, _answering) = context.update(with_mcp_on(start_automation));
    let other_client = client.new_connection();
    let exchanges = [client.begin_exchange(), other_client.begin_exchange()];

    // Act
    let mut progress = vec![exit(&context)];
    for exchange in exchanges {
        assert!(exchange.is_some(), "the client is in the same process");
        drop(exchange);
        context.run_until_parked();
        progress.push(context.read(exit_progress));
    }

    // Assert
    assert_eq!(progress, [ExitProgress::Finishing, ExitProgress::Finishing, ExitProgress::Ended]);
}

/// Covers EXITING-004 and EXITING-011: what was answered before is not waited for, and an agent that takes no answers holds nothing up.
#[test]
fn begin_exchange_when_the_answer_never_gets_out_should_not_keep_rustide_for_long() {
    for is_stuck in [false, true] {
        // Arrange
        let context = TestAppContext::single();
        let (client, _answering) = context.update(with_mcp_on(start_automation));
        drop(client.begin_exchange());
        let _stuck = is_stuck.then(|| client.begin_exchange());

        // Act
        let at_once = exit(&context);
        context.executor().advance_clock(Duration::from_secs(2));
        context.run_until_parked();

        // Assert
        assert_eq!(at_once, if is_stuck { ExitProgress::Finishing } else { ExitProgress::Ended });
        assert_eq!(context.read(exit_progress), ExitProgress::Ended);
    }
}

/// Automation can be started more than once in a process, and all of it is waited for.
#[test]
fn start_automation_when_called_again_should_register_what_it_finishes_once() {
    // Arrange
    let context = TestAppContext::single();
    let (_first, _first_answering) = context.update(with_mcp_on(start_automation));
    let (second, _second_answering) = context.update(with_mcp_on(start_automation));
    let exchange = second.begin_exchange();

    // Act
    let progress = exit(&context);

    // Assert
    assert_eq!(context.read(exit_works).len(), 1);
    assert_eq!(progress, ExitProgress::Finishing);
    drop(exchange);
    context.run_until_parked();
    assert_eq!(context.read(exit_progress), ExitProgress::Ended);
}

/// A Rustide in another process waits for its own side of the connection, so its clients have nothing to hold.
#[test]
fn begin_exchange_when_rustide_is_not_in_this_process_should_return_nothing() {
    // Arrange
    let client = FakeAutomationClient::default();

    // Act
    let exchange = client.begin_exchange();

    // Assert
    assert!(exchange.is_none());
}
