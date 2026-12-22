//! The [`PendingDebugAnswer`] and [`DebugAnswer`] types.

use rustide_debug_adapter::{AdapterResponse, CallFrameId, DebugAdapterError, PendingAdapterResponse, VariableSetId};

/// What a [`crate::DebugSession`] asked the debugger for, by which it knows what an answer means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnswerPurpose {
    /// Opening the conversation with the debugger.
    Opening,
    /// Handing the program to the debugger.
    Launching,
    /// Telling the debugger that nothing more is to be set before the program starts.
    Configuring,
    /// Letting the paused program run on.
    Resuming {
        /// How often the session had paused when it asked: an answer to an earlier pause says nothing about the present one.
        pause_count: u64,
    },
    /// Letting the paused program take a step.
    Stepping {
        /// How often the session had paused when it asked.
        pause_count: u64,
    },
    /// Pausing the running program.
    Pausing,
    /// Asking which threads the program has, to pause one of them.
    FindingThreadToPause,
    /// Asking for the frames of the thread that paused.
    ListingFrames {
        /// How often the session had paused when it asked.
        pause_count: u64,
    },
    /// Asking for the exception that the program paused at.
    DescribingException {
        /// How often the session had paused when it asked.
        pause_count: u64,
    },
    /// Asking for the scopes of a frame.
    ListingScopes {
        /// How often the session had paused when it asked.
        pause_count: u64,
        /// The frame.
        frame_id: CallFrameId,
    },
    /// Asking for variables of a set.
    ListingVariables {
        /// How often the session had paused when it asked.
        pause_count: u64,
        /// The set.
        set: VariableSetId,
        /// How many of the set's first variables were left out.
        first: u32,
    },
    /// Telling the breakpoints of a source file.
    SettingBreakpoints {
        /// Which telling of breakpoints of the session it is: an answer to an earlier one for the same file says nothing about the present breakpoints.
        revision: u64,
    },
}

/// An answer of the debugger that a [`crate::DebugSession`] waits for. Dropping it tells the debugger that its request is not wanted any more
/// (DEBUGRUN-027).
#[derive(Debug)]
pub struct PendingDebugAnswer {
    /// What the session asked for.
    purpose: AnswerPurpose,
    /// Where the debugger's answer arrives.
    response: PendingAdapterResponse,
}

impl PendingDebugAnswer {
    /// Creates the pending answer of the request that the session sent for `purpose`, whose answer arrives at `response`.
    pub(crate) const fn new(purpose: AnswerPurpose, response: PendingAdapterResponse) -> Self {
        Self { purpose, response }
    }

    /// Waits for the debugger's answer, which never takes longer than the answer time limit (DEBUGRUN-026), and returns it for
    /// [`crate::DebugSession::handle_answer`].
    pub async fn answer(self) -> DebugAnswer {
        let Self { purpose, response } = self;
        DebugAnswer { purpose, result: response.await }
    }
}

/// An answer of the debugger, or why there is none, with what the session had asked for.
#[derive(Debug)]
pub struct DebugAnswer {
    /// What the session asked for.
    pub(crate) purpose: AnswerPurpose,
    /// The debugger's answer, or why there is none.
    pub(crate) result: Result<AdapterResponse, DebugAdapterError>,
}

#[cfg(test)]
#[path = "../tests/unit/pending_debug_answer.rs"]
mod tests;
