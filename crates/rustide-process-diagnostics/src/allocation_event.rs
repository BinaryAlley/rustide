//! The [`AllocationEvent`] type.

use crate::{ProcessDiagnosticsError, ToldAllocations, ToldMethods};

/// Something that an [`AllocationWatch`](crate::AllocationWatch) tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllocationEvent {
    /// The runtime tells of the allocations from now on.
    Listening,
    /// The runtime chooses its samples at random. All samples that this watch has told before are taken back, because these stand for the same bytes.
    ChosenAtRandom,
    /// Something was allocated.
    Allocated(ToldAllocations),
    /// Methods were compiled, or the runtime tells which ones it has.
    MethodsTold(ToldMethods),
    /// The runtime has told all methods that it had when it was asked, some time ago.
    MethodsComplete,
    /// No more names of methods follow, because of this. The allocations go on.
    MethodsEnded(ProcessDiagnosticsError),
    /// Nothing more follows, because of this. What was told before is right.
    Ended(ProcessDiagnosticsError),
}
