//! The [`DebugSessionStep`] type.

use rustide_debug_adapter::OutputCategory;

use crate::{DebugSessionEvent, FinishedPlan, PendingDebugAnswer};

/// What followed from one thing that a [`crate::DebugSession`] took: what happened in the session, and the answers of the debugger that the session now
/// waits for.
#[derive(Debug, Default)]
#[must_use = "a session only goes on when each answer it waits for is brought back to it"]
pub struct DebugSessionStep {
    /// What happened, in order.
    pub events: Vec<DebugSessionEvent>,
    /// The plans that ended, in order: each that [`crate::DebugSession::evaluate_plan`] has taken comes here exactly once.
    pub finished_plans: Vec<FinishedPlan>,
    /// The answers the session waits for. Whoever owns the session waits for each and hands it to [`crate::DebugSession::handle_answer`]; dropping one tells
    /// the debugger that its request is not wanted any more (DEBUGRUN-027).
    pub pending: Vec<PendingDebugAnswer>,
    /// The category that has just written text whose line has not ended, which is held. Whoever owns the session calls
    /// [`crate::DebugSession::show_held_output`] when [`crate::HELD_OUTPUT_PATIENCE`] has passed without another step that names the category
    /// (DEBUGRUN-006).
    pub held_output: Option<OutputCategory>,
    /// Whether somebody has to look whether the program stands still because of the debugger. Whoever owns the session calls
    /// [`crate::DebugSession::look_for_standstill`] once [`crate::STANDSTILL_LOOK_INTERVAL`] has passed. A later step that says so begins the time anew
    /// (DEBUGRUN-130).
    pub should_look_for_standstill: bool,
}
