//! The [`PendingDebugAnswer`] and [`DebugAnswer`] types.

use std::{
    future::poll_fn,
    pin::{Pin, pin},
    task::Poll,
};

use rustide_debug_adapter::{AdapterResponse, CallFrameId, DebugAdapterError, PendingAdapterResponse, VariableSetId};

use crate::pause_watch::PauseWatch;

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
        /// Whether requests for scopes or variables were cancelled for that.
        has_cancelled: bool,
    },
    /// Letting the paused program take a step.
    Stepping {
        /// How often the session had paused when it asked.
        pause_count: u64,
        /// Whether requests for scopes or variables were cancelled for that.
        has_cancelled: bool,
    },
    /// Letting go of the program, which runs on without the debugger.
    Detaching {
        /// Whether requests for scopes or variables were cancelled for that.
        has_cancelled: bool,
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
    /// Asking for the threads of the paused program, to list them.
    ListingThreads {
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
    /// Asking for the value of an expression of the user, or for the members of that value.
    Evaluating {
        /// Which evaluation of the session it is: an answer to an earlier one, which was given up, says nothing about the present one.
        evaluation: u64,
    },
    /// Telling the breakpoints of a source file.
    SettingBreakpoints {
        /// Which telling of breakpoints of the session it is: an answer to an earlier one for the same file says nothing about the present breakpoints.
        revision: u64,
    },
    /// Telling the exceptions that the program is to pause at.
    SettingExceptionBreaks,
    /// Finding out whether the program pauses at the breakpoints where it stands, and letting it go on when it does not (BREAKPOINT-082).
    Deciding {
        /// Which decision of the session it is.
        decision: u64,
    },
    /// Asking for a call of the program to see whether it stands still (DEBUGRUN-130).
    LookingForStandstill {
        /// Which look of the session it is: an answer to an earlier one says nothing about the program since.
        look: u64,
    },
    /// Asking how many calls are on the call stack of the thread that is about to take a step.
    CountingCalls {
        /// How often the session had paused when it asked.
        pause_count: u64,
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
    /// The pause of the program that the session asked about, with which the answer stops being wanted; `None` for an answer that stays wanted whatever
    /// the program does.
    pause: Option<PauseWatch>,
}

impl PendingDebugAnswer {
    /// Creates the pending answer of the request that the session sent for `purpose`, whose answer arrives at `response`. It stays wanted until it comes.
    pub(crate) const fn new(purpose: AnswerPurpose, response: PendingAdapterResponse) -> Self {
        Self { purpose, response, pause: None }
    }

    /// Creates the pending answer of the request that the session sent for `purpose` about the pause that `pause` tells of, whose answer arrives at
    /// `response`. It is wanted only while that pause lasts (DEBUGRUN-027).
    pub(crate) const fn about_pause(purpose: AnswerPurpose, response: PendingAdapterResponse, pause: PauseWatch) -> Self {
        Self { purpose, response, pause: Some(pause) }
    }

    /// Waits for the debugger's answer, which never takes longer than the answer time limit (DEBUGRUN-026), and returns it for
    /// [`crate::DebugSession::handle_answer`].
    ///
    /// An answer about a pause of the program is waited for only while that pause lasts. When the pause is over first, the request is cancelled at the
    /// debugger, and what is returned is [`DebugAdapterError::RequestCancelled`] in place of an answer (DEBUGRUN-027).
    pub async fn answer(self) -> DebugAnswer {
        let Self { purpose, mut response, pause } = self;
        let Some(pause) = pause else { return DebugAnswer { purpose, result: response.await } };
        let mut pause_end = pin!(pause.ended());
        let result = poll_fn(|context| {
            if let Poll::Ready(answered) = Pin::new(&mut response).poll(context) {
                return Poll::Ready(answered);
            }
            pause_end.as_mut().poll(context).map(|()| Err(DebugAdapterError::RequestCancelled))
        })
        .await;
        // Dropping the response before its answer came is what tells the debugger that the request is not wanted any more.
        drop(response);
        DebugAnswer { purpose, result }
    }
}

/// An answer of the debugger, or why there is none, with what the session had asked for. There is none, too, when the session wants it no longer.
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
