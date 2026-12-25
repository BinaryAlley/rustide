//! The [`HeldRun`] and [`RunWish`] types.

use rustide_debug_adapter::DebuggedThreadId;

use crate::{DebugStepKind, RunDestination};

/// How the paused program is to be let run, from the command until the debugger is asked. That is at once, unless the breakpoints where the program stands were
/// not looked at yet (BREAKPOINT-081).
#[derive(Debug)]
pub(crate) struct HeldRun {
    /// The thread by which the program is let run.
    pub(crate) thread_id: DebuggedThreadId,
    /// What the program is to do.
    pub(crate) wish: RunWish,
    /// Whether requests about variables were cancelled for it (DEBUGRUN-027).
    pub(crate) has_cancelled: bool,
}

/// What the paused program is to do.
#[derive(Debug)]
pub(crate) enum RunWish {
    /// Run on.
    Resume,
    /// Run on until it comes to a place.
    RunTo(RunDestination),
    /// Take a step.
    Step(DebugStepKind),
}
