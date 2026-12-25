//! Unit tests for [`HeldBreakpointError`]. What a client does with it is tested with the client.

use std::time::Instant;

use super::HeldBreakpointError;
use crate::{AdapterBreakpointId, BreakpointStatus, DebugAdapterEvent, OutputCategory};

/// Returns the event that `text` was written in `category`.
fn written(category: OutputCategory, text: &str) -> DebugAdapterEvent {
    DebugAdapterEvent::Output { category, text: text.to_owned() }
}

/// Returns the event that the debugger says `message` of a breakpoint.
fn said(message: Option<&str>) -> DebugAdapterEvent {
    let status =
        BreakpointStatus { id: AdapterBreakpointId::new(1), line: 22, is_bound: true, message: message.map(str::to_owned), end_line: None, source: None };
    DebugAdapterEvent::BreakpointChanged { status }
}

/// Covers BREAKPOINT-083: only text on the error stream that begins as the debugger's own is held, for a while, and it comes back as it was.
#[test]
fn of_when_given_events_should_hold_only_what_can_be_the_debuggers_error() {
    // Arrange
    let now = Instant::now();
    let own = written(OutputCategory::StandardError, "Breakpoint error: no such name - Cart.cs:22\n");
    let others = [
        written(OutputCategory::StandardOutput, "Breakpoint error: no such name - Cart.cs:22\n"),
        written(OutputCategory::StandardError, "An error"),
        written(OutputCategory::StandardError, ""),
        said(Some("Breakpoint error: no such name")),
    ];

    // Act
    let held = HeldBreakpointError::of(own.clone(), now);
    let given_back = others.clone().map(|event| HeldBreakpointError::of(event, now));

    // Assert
    assert!(held.as_ref().is_ok_and(|held| held.deadline() > now), "held: {held:?}");
    assert_eq!(held.map(HeldBreakpointError::into_event), Ok(own));
    assert_eq!(given_back, others.map(Err));
}

/// Covers BREAKPOINT-083: the event behind the text tells the same when it is a change of a breakpoint whose message the text holds.
#[test]
fn is_told_by_when_the_next_event_has_the_message_should_be_true_for_that_alone() {
    // Arrange
    let own = written(OutputCategory::StandardError, "Breakpoint error: no such name - Cart.cs:22\n");
    let held = HeldBreakpointError::of(own.clone(), Instant::now()).expect("the text is held");
    let cases = [
        (said(Some("no such name")), true),
        (said(Some("another error")), false),
        (said(Some("")), false),
        (said(None), false),
        (own, false),
        (DebugAdapterEvent::Terminated, false),
    ];

    for (next, expected) in cases {
        // Act
        let is_told = held.is_told_by(&next);

        // Assert
        assert_eq!(is_told, expected, "next: {next:?}");
    }
}
