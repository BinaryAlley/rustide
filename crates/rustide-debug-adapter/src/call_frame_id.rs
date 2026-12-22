//! The [`CallFrameId`] type.

/// The identifier the debugger gives a frame on the call stack of a paused thread. It holds until the program runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct CallFrameId(i64);

impl CallFrameId {
    /// Creates the identifier with the number `id`, as the debugger reported it.
    pub const fn new(id: i64) -> Self {
        Self(id)
    }

    /// Returns the number the debugger knows the frame by.
    pub const fn get(self) -> i64 {
        self.0
    }
}

#[cfg(test)]
#[path = "../tests/unit/call_frame_id.rs"]
mod tests;
