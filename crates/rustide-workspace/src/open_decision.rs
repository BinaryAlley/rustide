//! The [`OpenDecision`], [`DecisionStage`] and [`DebuggerStop`] types.

use rustide_debug_adapter::{DebuggedThreadId, PauseReason};

use crate::breakpoint_decision::BreakpointDecision;

/// What a session is finding out about the breakpoints at the place where the debugger has paused the program (BREAKPOINT-082).
#[derive(Debug)]
pub(crate) struct OpenDecision {
    /// Which decision of the session it is. The debugger's answers for it carry the number, so an answer for an earlier one means nothing.
    pub(crate) number: u64,
    /// What the debugger has said of the pause.
    pub(crate) stopped: DebuggerStop,
    /// Whether the session does not tell of the pause, because the program may go on.
    pub(crate) is_hidden: bool,
    /// Whether the program stands at the place that it was to run to, where it pauses whatever the breakpoints say (DEBUGRUN-120).
    pub(crate) is_at_destination: bool,
    /// How many calls are on the call stack of the thread that paused, as far as the debugger told.
    pub(crate) call_count: Option<u64>,
    /// How far it has come.
    pub(crate) stage: DecisionStage,
}

/// How far an [`OpenDecision`] has come. At each stage the debugger owes one answer.
#[derive(Debug)]
pub(crate) enum DecisionStage {
    /// The debugger was asked where the program stands.
    FindingPlace,
    /// The breakpoints there are gone through.
    Deciding(Box<BreakpointDecision>),
    /// The debugger was asked how many calls are on the call stack of the thread that takes a step.
    CountingCalls,
    /// The debugger was asked to let the program go on.
    GoingOn,
}

/// What the debugger says when it has paused the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DebuggerStop {
    /// Why the program has paused.
    pub(crate) reason: PauseReason,
    /// The thread that paused, when the debugger told it.
    pub(crate) thread_id: Option<DebuggedThreadId>,
    /// What the debugger says beyond the reason.
    pub(crate) text: Option<String>,
}
