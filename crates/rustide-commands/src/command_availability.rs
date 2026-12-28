//! The [`CommandAvailability`] type.

/// Whether a command does something yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandAvailability {
    /// The command works.
    Available,
    /// The command is shown where it belongs but does nothing yet; running it says so instead of pretending to work.
    NotImplemented,
    /// The command works when it is given the argument with this name, and does nothing yet without it, as when a dialog that asks a person for it is still
    /// missing. No control gives arguments of itself, so controls mark it like one that is not implemented, and running it without the argument says so.
    OnlyWith(&'static str),
}
