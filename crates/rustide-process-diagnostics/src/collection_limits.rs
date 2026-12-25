//! The [`CollectionLimits`] type.

use std::time::Duration;

use crate::runtime_access::AccessLimits;

/// How often the numbers of a process are asked for, and how long is waited for what may never come.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CollectionLimits {
    /// The time from one measurement of memory and processor to the next (DIAGTOOLS-046).
    pub(crate) measuring_interval: Duration,
    /// The shortest stretch of session time that the use of the processors is worked out for. The operating system counts in steps that are too coarse for
    /// less.
    pub(crate) shortest_stretch: Duration,
    /// The time from one attempt to reach the runtime to the next.
    pub(crate) retry_interval: Duration,
    /// How much session time the runtime has to begin telling about garbage collections (DIAGTOOLS-114).
    pub(crate) answer_limit: Duration,
    /// How long one read from the runtime may last. This is also how long a thread goes on after it is no longer wanted.
    pub(crate) longest_read: Duration,
    /// How much session time the process may take to end after its runtime has stopped telling. On a busy computer a program was seen to take 24 seconds.
    pub(crate) ending_limit: Duration,
    /// How long the runtime may take to stop after it was asked to.
    pub(crate) stopping_limit: Duration,
}

impl CollectionLimits {
    /// Returns those of them that hold for each access to the runtime.
    pub(crate) const fn access(self) -> AccessLimits {
        AccessLimits { retry_interval: self.retry_interval, longest_read: self.longest_read, stopping_limit: self.stopping_limit }
    }
}

impl Default for CollectionLimits {
    fn default() -> Self {
        Self {
            measuring_interval: Duration::from_millis(220),
            shortest_stretch: Duration::from_millis(100),
            retry_interval: Duration::from_millis(100),
            answer_limit: Duration::from_secs(30),
            longest_read: Duration::from_millis(200),
            ending_limit: Duration::from_secs(60),
            stopping_limit: Duration::from_secs(1),
        }
    }
}
