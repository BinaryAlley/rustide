//! The [`DiagnosticSource`] type.

/// Where some of the numbers of a process come from. When one source fails, the others go on (DIAGTOOLS-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiagnosticSource {
    /// The operating system, for the memory and the use of the processors.
    ProcessUsage,
    /// The .NET runtime of the program, for the garbage collections.
    GarbageCollections,
    /// The .NET runtime of the program, for the exceptions that it throws.
    Exceptions,
}
