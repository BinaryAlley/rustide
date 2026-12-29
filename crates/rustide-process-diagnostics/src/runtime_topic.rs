//! The [`RuntimeTopic`] type.

use crate::{
    DiagnosticSource,
    diagnostics_message::{collect_request, exceptions_request, memory_request},
};

/// Something that a .NET runtime is asked to tell about. Each has a connection and a thread of its own, so that a program that throws without end keeps nothing
/// else from being told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RuntimeTopic {
    /// The garbage collections.
    GarbageCollections,
    /// The exceptions that the program throws.
    Exceptions,
    /// The garbage collections with the sizes of the heap after each, and how much is allocated between them (MEMPROF-023).
    Memory,
}

impl RuntimeTopic {
    /// Those that a debugging session tells about.
    pub(crate) const ALL: &[Self] = &[Self::GarbageCollections, Self::Exceptions];

    /// Returns the source of the numbers that it brings.
    pub(crate) const fn source(self) -> DiagnosticSource {
        match self {
            Self::GarbageCollections | Self::Memory => DiagnosticSource::GarbageCollections,
            Self::Exceptions => DiagnosticSource::Exceptions,
        }
    }

    /// Returns the name of the thread that waits for it.
    pub(crate) const fn thread_name(self) -> &'static str {
        match self {
            Self::GarbageCollections => "garbage collections",
            Self::Exceptions => "thrown exceptions",
            Self::Memory => "managed memory",
        }
    }

    /// Returns the message that asks a runtime to tell about it.
    pub(crate) fn request(self) -> Vec<u8> {
        match self {
            Self::GarbageCollections => collect_request(),
            Self::Exceptions => exceptions_request(),
            Self::Memory => memory_request(),
        }
    }
}
