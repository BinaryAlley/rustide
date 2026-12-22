//! The [`DebugPhase`] type.

/// How far the debugging session is, as its commands and the state `debug.session` tell it (DEBUGRUN-001, DEBUGRUN-076).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugPhase {
    /// There is no session.
    Stopped,
    /// The debugger was handed the program and has not said yet that it runs.
    Starting,
    /// The program runs.
    Running,
    /// The program is paused.
    Paused,
}

impl DebugPhase {
    /// Returns the word that the state `debug.session` has for the phase.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Paused => "paused",
        }
    }

    /// Returns whether there is a session in this phase.
    #[must_use]
    pub const fn is_session(self) -> bool {
        match self {
            Self::Stopped => false,
            Self::Starting | Self::Running | Self::Paused => true,
        }
    }

    /// Returns what the title of the main window says about the session after the solution's name: that the program runs, from the moment the session
    /// begins, or that it is being debugged, while it is paused; `None` without a session (DEBUGRUN-002).
    pub(crate) const fn title_words(self) -> Option<&'static str> {
        match self {
            Self::Stopped => None,
            Self::Starting | Self::Running => Some("Running"),
            Self::Paused => Some("Debugging"),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/debug_phase.rs"]
mod tests;
