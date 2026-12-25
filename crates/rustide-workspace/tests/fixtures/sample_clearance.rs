//! The clearance that a person gets for having something evaluated.

use crate::{EvaluationCause, EvaluationClearance, EvaluationGate, EvaluationWork};

/// Returns the clearance for a person who has a solution loaded, for tests that are about something else.
///
/// # Panics
///
/// Never: a person may always have everything evaluated.
#[expect(clippy::expect_used, reason = "the gate never refuses a person")]
pub fn persons_clearance() -> EvaluationClearance {
    EvaluationGate::default().decide(EvaluationCause::Person, EvaluationWork::Load).expect("a person may always")
}
