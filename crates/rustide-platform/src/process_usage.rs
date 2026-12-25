//! The [`ProcessUsage`] type.

use std::time::Duration;

/// How much memory and processor time a process uses, as the operating system counts it at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessUsage {
    /// The private bytes: the memory that belongs to the process alone. Each system counts it in its own way (DIAGTOOLS-112):
    ///
    /// - Windows: the private commit charge, which is what the system has promised to the process and shares with no other one, in memory or in the page file,
    ///   also when the process has not touched it yet;
    /// - Linux: the anonymous memory that is resident (`RssAnon`) or swapped out (`VmSwap`), which leaves out what is only reserved;
    /// - macOS: the physical footprint, which includes compressed memory and is what Activity Monitor shows.
    pub private_bytes: u64,
    /// The time that all threads of the process together have run on processors since it started, in its own code and in the system's.
    pub processor_time: Duration,
}
