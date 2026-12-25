//! The [`EvaluationRefusal`] type.

/// Why an [`crate::EvaluationGate`] lets something not be evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EvaluationRefusal {
    /// The agent behind it needs the permission Run Programs.
    #[error("an AI agent needs the permission Run Programs for this")]
    NeedsRunPrograms,
    /// The agent behind it needs the permission Open Solutions.
    #[error("an AI agent needs the permission Open Solutions for this")]
    NeedsOpenSolutions,
    /// Nobody asks for it, and an agent has changed files that it is made from, so it waits for a person (MCPOPTIONS-065).
    #[error("an AI agent changed files that the projects are built from, so this waits for a person")]
    Waits,
}
