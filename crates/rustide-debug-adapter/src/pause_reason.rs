//! The [`PauseReason`] type.

/// Why the debugged program paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
pub enum PauseReason {
    /// A step came to its end.
    #[serde(rename = "step")]
    Step,
    /// The program reached a breakpoint.
    #[serde(rename = "breakpoint")]
    Breakpoint,
    /// The program threw an exception that the debugger pauses at.
    #[serde(rename = "exception")]
    Exception,
    /// The client asked the program to pause.
    #[serde(rename = "pause")]
    Requested,
    /// The program reached its first statement and was started to pause there.
    #[serde(rename = "entry")]
    Entry,
    /// The debugger said why in a message that was too long to be read, so nobody knows (DEBUGRUN-026). The protocol has no such reason.
    #[serde(skip)]
    Unknown,
}

#[cfg(test)]
#[path = "../tests/unit/pause_reason.rs"]
mod tests;
