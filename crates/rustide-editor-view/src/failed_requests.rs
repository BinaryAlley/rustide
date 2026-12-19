//! The [`FailedRequests`] type.

use std::time::{Duration, Instant};

/// How long after a failure the same thing is asked for again at the earliest (SYNTAX-083).
const PAUSE_AFTER_FAILURE: Duration = Duration::from_secs(1);

/// After how many failures in a row nothing is asked for any more until something has changed (SYNTAX-083).
const FAILURES_BEFORE_GIVING_UP: u32 = 3;

/// The requests of the semantic pass that failed in a row, which decide when it may ask again, so that a language service that always fails is not asked with
/// every frame.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FailedRequests {
    /// How many failed since the last answer.
    count: u32,
    /// When the last one failed, and which run of the language service it was; `None` when none did.
    last: Option<(Instant, u64)>,
}

impl FailedRequests {
    /// Counts a request that failed at `now`, after which the language service is in its run `service_run`.
    pub(crate) const fn add(&mut self, now: Instant, service_run: u64) {
        self.count = self.count.saturating_add(1);
        self.last = Some((now, service_run));
    }

    /// Returns whether any failed since the last answer.
    pub(crate) const fn are_there(&self) -> bool {
        self.count > 0
    }

    /// Returns how long to wait from `now` on before asking again, or `None` when that has to wait until something changes. A language service that was started
    /// anew since the last failure, so that it is in another run, is asked as if none had failed.
    pub(crate) fn pause(&mut self, now: Instant, service_run: u64) -> Option<Duration> {
        let Some((failed_at, failed_run)) = self.last else { return Some(Duration::ZERO) };
        if failed_run != service_run {
            *self = Self::default();
            return Some(Duration::ZERO);
        }
        (self.count < FAILURES_BEFORE_GIVING_UP).then(|| PAUSE_AFTER_FAILURE.saturating_sub(now.saturating_duration_since(failed_at)))
    }
}

#[cfg(test)]
#[path = "../tests/unit/failed_requests.rs"]
mod tests;
