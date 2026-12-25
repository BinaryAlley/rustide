//! The [`PausedFrames`] type.

use rustide_debug_adapter::CallFrame;

/// What a debugging session knows of the call stack of the thread that paused (DEBUGRUN-050, DEBUGRUN-056).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PausedFrames {
    /// Nothing: the program is not paused, or the debugger has not answered yet.
    #[default]
    Unknown,
    /// The newest frames of the call stack.
    Listed {
        /// The frames, the newest first. The source of one whose path has more than 4,096 characters has an empty name and an empty path: there is one, and
        /// where it is counts as not known (DEBUGRUN-110).
        frames: Vec<CallFrame>,
        /// How many frames the call stack has, when the debugger told it. A very deep call stack has more than are listed.
        total_count: Option<u64>,
    },
    /// The debugger refused to list the frames.
    Refused {
        /// Why, as a sentence with the debugger's words.
        reason: String,
    },
}
