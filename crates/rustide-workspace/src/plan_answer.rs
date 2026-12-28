//! The [`PlanAnswer`] and [`FinishedPlan`] types.

use rustide_debug_adapter::EvaluatedValue;

use crate::ExpressionFailure;

/// What came of a plan that [`crate::DebugSession::evaluate_plan`] had carried out (EXPREAD-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanAnswer {
    /// The value of the expression. Its members can be listed with [`crate::DebugSession::list_variables`] while the pause lasts. After something was set this
    /// is what was read afterwards, which can be the old value when nothing was set in truth.
    Value(EvaluatedValue),
    /// A call has run that has no result.
    NoValue,
    /// There is no value. When something was to be set, it can be set all the same if only reading it again failed.
    Failed(ExpressionFailure),
    /// It was withdrawn before it had begun ([`crate::DebugSession::withdraw_plan`]).
    Withdrawn,
    /// The program was let run on before the answer was there.
    RanOn,
    /// The session ended before the answer was there, which the expression itself can have brought about.
    SessionEnded,
}

/// The end of a plan, which comes exactly once for each that a session has taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishedPlan {
    /// The number that whoever asked gave the plan.
    pub number: u64,
    /// What came of it.
    pub answer: PlanAnswer,
}
