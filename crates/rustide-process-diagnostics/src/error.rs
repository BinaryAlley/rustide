//! The [`ProcessDiagnosticsError`] type.

use std::time::Duration;

/// Why some numbers of a process are not collected. The messages can be shown to the user (DIAGTOOLS-008).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcessDiagnosticsError {
    /// The operating system does not tell how much the process uses.
    #[error("the operating system does not tell how much memory and processor time the program uses: {reason}")]
    UsageRefused {
        /// What the operating system reported.
        reason: String,
    },
    /// No runtime listened for diagnostics.
    #[error("no .NET runtime that tells about garbage collections was found in the program within {} seconds", limit.as_secs())]
    NoRuntime {
        /// How much session time it had.
        limit: Duration,
    },
    /// A runtime listened and did not answer.
    #[error("the .NET runtime of the program did not answer within {} seconds", limit.as_secs())]
    NoAnswer {
        /// How much session time it had.
        limit: Duration,
    },
    /// The runtime does not want to tell about garbage collections.
    #[error("the .NET runtime of the program refused to tell about garbage collections (error {code:#010X})")]
    RuntimeRefused {
        /// The code that the runtime gave as the reason.
        code: u32,
    },
    /// What the runtime sent is not what its protocol describes.
    #[error("what the .NET runtime of the program sent about garbage collections makes no sense: {problem}")]
    Unreadable {
        /// What is wrong with it.
        problem: &'static str,
    },
    /// The runtime stopped telling while the program went on.
    #[error("the .NET runtime of the program stopped telling about garbage collections")]
    RuntimeStopped,
    /// The operating system gave no thread to collect on.
    #[error("the numbers cannot be collected because no thread could be started: {reason}")]
    NoThread {
        /// What the operating system reported.
        reason: String,
    },
}
