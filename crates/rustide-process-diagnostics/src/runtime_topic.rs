//! The [`RuntimeTopic`] type.

use crate::{
    DiagnosticSource,
    diagnostics_message::{collect_request, exceptions_request},
};

/// Something that a .NET runtime is asked to tell about. Each has a connection and a thread of its own, so that a program that throws without end keeps nothing
/// else from being told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RuntimeTopic {
    /// The garbage collections.
    GarbageCollections,
    /// The exceptions that the program throws.
    Exceptions,
}

impl RuntimeTopic {
    /// All of them.
    pub(crate) const ALL: &[Self] = &[Self::GarbageCollections, Self::Exceptions];

    /// Returns the source of the numbers that it brings.
    pub(crate) const fn source(self) -> DiagnosticSource {
        match self {
            Self::GarbageCollections => DiagnosticSource::GarbageCollections,
            Self::Exceptions => DiagnosticSource::Exceptions,
        }
    }

    /// Returns the name of the thread that waits for it.
    pub(crate) const fn thread_name(self) -> &'static str {
        match self {
            Self::GarbageCollections => "garbage collections",
            Self::Exceptions => "thrown exceptions",
        }
    }

    /// Returns the message that asks a runtime to tell about it.
    pub(crate) fn request(self) -> Vec<u8> {
        match self {
            Self::GarbageCollections => collect_request(),
            Self::Exceptions => exceptions_request(),
        }
    }
}
