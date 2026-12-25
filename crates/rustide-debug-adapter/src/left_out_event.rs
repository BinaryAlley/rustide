//! The [`LeftOutEvent`] type.

/// What is known of an event that was too long to be kept or nested too deeply to be read: what its name alone tells (DEBUGRUN-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeftOutEvent {
    /// The debugged program paused. Why, and in which thread, is not known.
    Paused,
    /// The debugged program runs on.
    Resumed,
    /// The debugged program ended. Its exit code is not known.
    Exited,
    /// The debugger is done with the session.
    Terminated,
    /// Something else, or an event without a name, from which nothing follows.
    Other,
}

impl LeftOutEvent {
    /// Returns what is known of the event that the protocol names `name`; `None` stands for one that did not tell its name.
    pub(crate) fn named(name: Option<&str>) -> Self {
        match name {
            Some("stopped") => Self::Paused,
            Some("continued") => Self::Resumed,
            Some("exited") => Self::Exited,
            Some("terminated") => Self::Terminated,
            Some(_) | None => Self::Other,
        }
    }
}
