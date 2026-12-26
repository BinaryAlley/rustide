//! The [`PausedCall`] type.

use rustide_debug_adapter::CallFrameId;

/// A call of a paused program, in one pause of one session. It stands for nothing any more as soon as the program runs on, also when the program is paused at
/// the same place again ([`crate::DebugService::evaluate_in`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PausedCall {
    /// The number of the start that began the session.
    pub(crate) start: u64,
    /// The number of the pause within the session.
    pub(crate) pause: u64,
    /// What the debugger calls the call.
    pub(crate) frame_id: CallFrameId,
}
