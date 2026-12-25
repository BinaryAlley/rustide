//! The [`UsageMeasurement`] type.

use std::time::Duration;

use crate::ProcessorShare;

/// One value of the memory and of the use of the processors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UsageMeasurement {
    /// The session time of the value.
    pub time: Duration,
    /// The private bytes at this time. [`ProcessUsage::private_bytes`](rustide_platform::ProcessUsage::private_bytes) says what each operating system counts.
    pub private_bytes: u64,
    /// The average use of the processors since the value before.
    pub processor_share: ProcessorShare,
}
