//! The [`EvaluationCause`] type.

/// Who causes that something is evaluated, for an [`crate::EvaluationGate`] (MCPOPTIONS-066).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvaluationCause {
    /// A person, who may always.
    Person,
    /// An AI agent, with the permissions that are on at the moment.
    Agent {
        /// Whether Open Solutions is on.
        may_open_solutions: bool,
        /// Whether Run Programs is on.
        may_run_programs: bool,
    },
    /// Rustide itself, without anybody asking for it just then. It is also the cause of whatever does not say who is behind it.
    Rustide,
}
