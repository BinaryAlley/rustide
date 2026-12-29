//! The [`ExpressionReadings`] type.

use std::{collections::HashMap, sync::Arc};

use rustide_host_protocol::ReadExpressionOutcome;

use crate::ExpressionToRead;

/// The most answers that are kept (EXPREAD-005).
pub(crate) const KEPT_READINGS: usize = 1_000;

/// What the language service has said of expressions, so that a pause at the same statement asks nothing (EXPREAD-005). When there are too many, the one goes
/// that was not needed for the longest time.
#[derive(Debug, Default)]
pub(crate) struct ExpressionReadings {
    /// The answers, each with the count of uses when it was needed last.
    kept: HashMap<ExpressionToRead, (u64, Arc<ReadExpressionOutcome>)>,
    /// How often an answer was kept or needed.
    use_count: u64,
}

impl ExpressionReadings {
    /// Returns the answer to `asked` when it is kept.
    pub(crate) fn find(&mut self, asked: &ExpressionToRead) -> Option<Arc<ReadExpressionOutcome>> {
        self.use_count = self.use_count.saturating_add(1);
        let (used, outcome) = self.kept.get_mut(asked)?;
        *used = self.use_count;
        Some(Arc::clone(outcome))
    }

    /// Keeps `outcome` as the answer to `asked`.
    pub(crate) fn keep(&mut self, asked: ExpressionToRead, outcome: Arc<ReadExpressionOutcome>) {
        self.use_count = self.use_count.saturating_add(1);
        if self.kept.len() >= KEPT_READINGS && !self.kept.contains_key(&asked) {
            let oldest = self.kept.iter().min_by_key(|(_, (used, _))| *used).map(|(oldest, _)| oldest.clone());
            if let Some(oldest) = oldest {
                self.kept.remove(&oldest);
            }
        }
        self.kept.insert(asked, (self.use_count, outcome));
    }

    /// Forgets all answers.
    pub(crate) fn clear(&mut self) {
        self.kept.clear();
    }
}

#[cfg(test)]
#[path = "../tests/unit/expression_readings.rs"]
mod tests;
