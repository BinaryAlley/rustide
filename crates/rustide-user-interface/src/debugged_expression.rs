//! The [`DebuggedExpression`] type.

use rustide_workspace::ExpressionAnswer;

/// What came of an expression that [`crate::DebugService::evaluate`] had evaluated in the paused program, as the service tells it to whoever subscribes to it.
///
/// It is what a program holds, so nothing tells it to an agent that may not read what a program writes (IMMEDIATE-023).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebuggedExpression {
    /// The number of the evaluation.
    pub number: u64,
    /// What came of it.
    pub answer: ExpressionAnswer,
}
