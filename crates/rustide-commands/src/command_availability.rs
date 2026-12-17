//! The [`CommandAvailability`] type.

/// Whether a command does something yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandAvailability {
    /// The command works.
    Available,
    /// The command is shown where it belongs but does nothing yet; running it says so instead of pretending to work.
    NotImplemented,
}
