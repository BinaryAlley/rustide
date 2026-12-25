//! The [`ProcessDiagnosticsEvent`] type.

use crate::{DiagnosticSource, GarbageCollection, ProcessDiagnosticsError, ThrownException, UsageMeasurement};

/// Something that a collection has found out about a process.
#[derive(Debug, Clone, PartialEq)]
pub enum ProcessDiagnosticsEvent {
    /// A new value of the memory and the use of the processors. The times of these values always rise.
    UsageMeasured(UsageMeasurement),
    /// A garbage collection. The runtime tells of it a moment later, so values with a later time can come before it.
    GarbageCollected(GarbageCollection),
    /// An exception that the program has thrown. The runtime tells of it a moment later, too.
    ExceptionThrown(ThrownException),
    /// A source tells no more in this session. The others go on.
    SourceFailed {
        /// The source.
        source: DiagnosticSource,
        /// Why.
        error: ProcessDiagnosticsError,
    },
}
