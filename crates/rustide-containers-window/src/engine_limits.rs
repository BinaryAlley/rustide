//! The [`EngineLimits`] type.

use std::time::Duration;

/// How long Rustide waits for the client of a container engine, and how much of its output it reads (CONTAINERS-110, CONTAINERS-111). A client that goes
/// beyond a limit is ended by force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineLimits {
    /// The time for a list, a description, a history or a log.
    pub read_time: Duration,
    /// The time for starting, stopping or removing something.
    pub action_time: Duration,
    /// The time for pruning.
    pub prune_time: Duration,
    /// The most bytes of the client's output.
    pub output_bytes: usize,
    /// The most bytes of the client's error output.
    pub error_bytes: usize,
}

impl Default for EngineLimits {
    fn default() -> Self {
        Self {
            read_time: Duration::from_secs(30),
            action_time: Duration::from_secs(120),
            prune_time: Duration::from_secs(300),
            output_bytes: 16 * 1024 * 1024,
            error_bytes: 64 * 1024,
        }
    }
}
