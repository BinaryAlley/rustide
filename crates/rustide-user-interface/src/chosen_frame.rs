//! The [`ChosenFrame`] type.

use rustide_commands::CommandOrigin;

/// The call that somebody has made the current one, as [`crate::DebugService`] tells it to whoever subscribes to the service (DEBUGRUN-112). It is told at
/// every choice, also when the call was the current one already, so that its source is shown again. The newest call, which is the current one at the beginning
/// of a pause, is told only when somebody chooses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChosenFrame {
    /// The place of the call among those of the paused thread, counted from zero for the newest.
    pub index: usize,
    /// For whom it was chosen. Whoever opens the file of the call does so for that one, and keeps the file from an agent that may not use it (DEBUGRUN-081).
    pub chosen_for: CommandOrigin,
}
