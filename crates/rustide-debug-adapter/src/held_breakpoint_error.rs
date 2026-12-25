//! The [`HeldBreakpointError`] type.

use std::time::{Duration, Instant};

use crate::{DebugAdapterEvent, OutputCategory};

/// What the debugger's text about a condition that it could not evaluate begins with.
const BEGINNING: &str = "Breakpoint error: ";

/// How long such a text waits for the next event. The debugger sends that at once, so only a text of the program itself waits this long.
const PATIENCE: Duration = Duration::from_secs(1);

/// Text on the error stream that can be the debugger's own about a condition that it could not evaluate. The debugger tells that a second time right behind it,
/// as a change of the breakpoint, and then the text is not reported (BREAKPOINT-083). Until the next event shows it, the text is held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeldBreakpointError {
    /// The text.
    text: String,
    /// Until when the text waits.
    deadline: Instant,
}

impl HeldBreakpointError {
    /// Returns what `event` tells when it is such a text, to be held from `now` on.
    ///
    /// # Errors
    ///
    /// Gives `event` back when it is anything else.
    pub(crate) fn of(event: DebugAdapterEvent, now: Instant) -> Result<Self, DebugAdapterEvent> {
        if let DebugAdapterEvent::Output { category: OutputCategory::StandardError, text } = &event
            && text.starts_with(BEGINNING)
        {
            Ok(Self { text: text.clone(), deadline: now + PATIENCE })
        } else {
            Err(event)
        }
    }

    /// Returns until when the text waits for the next event.
    pub(crate) const fn deadline(&self) -> Instant {
        self.deadline
    }

    /// Returns whether `next`, the event behind the text, tells the same, so that the text is the debugger's own.
    pub(crate) fn is_told_by(&self, next: &DebugAdapterEvent) -> bool {
        if let DebugAdapterEvent::BreakpointChanged { status } = next {
            status.message.as_ref().is_some_and(|message| !message.is_empty() && self.text.contains(message.as_str()))
        } else {
            false
        }
    }

    /// Returns the event that the text came with.
    pub(crate) fn into_event(self) -> DebugAdapterEvent {
        DebugAdapterEvent::Output { category: OutputCategory::StandardError, text: self.text }
    }
}

#[cfg(test)]
#[path = "../tests/unit/held_breakpoint_error.rs"]
mod tests;
