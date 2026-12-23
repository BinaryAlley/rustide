//! The [`EngineError`] type.

use thiserror::Error;

/// Why the client of the container engine gave nothing to show, or did not do what it was asked. What each one says is what the window says in place of a
/// list (CONTAINERS-016).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub(crate) enum EngineError {
    /// None of the client programs can be started (CONTAINERS-115).
    #[error("No container engine client was found. Rustide looks for the programs docker and podman.")]
    NoClient,
    /// The only client that Rustide tries, the one that the environment variable names, cannot be started (CONTAINERS-017).
    #[error("No container engine client was found. RUSTIDE_CONTAINER_CLIENT {}, and Rustide looks for no other.", named_client(.program))]
    NoNamedClient {
        /// The name of the program that the variable names, cleaned (CONTAINERS-113) and without its folders. It may be empty.
        program: String,
    },
    /// The client ended with an error code, or was ended from outside (CONTAINERS-116, CONTAINERS-117).
    #[error("The container engine did not answer. It may not be running.")]
    Failed {
        /// What the client wrote as its error, cleaned (CONTAINERS-113). It may be empty.
        client_error: String,
    },
    /// The client had not ended when its time was over, and was ended (CONTAINERS-110).
    #[error("The container engine's client did not answer in time, so Rustide ended it.")]
    TimedOut,
    /// The client printed more than Rustide reads, and was ended (CONTAINERS-111).
    #[error("The container engine's client printed more than Rustide reads, so nothing is shown.")]
    TooMuchOutput,
    /// Nothing that the client printed could be used (CONTAINERS-112).
    #[error("Rustide could not understand what the container engine's client printed.")]
    NotUnderstood,
    /// A container or an image has a name that Rustide does not hand to the client (CONTAINERS-105).
    #[error("The container engine named something in a way that Rustide does not pass on.")]
    RefusedName,
}

impl EngineError {
    /// Returns what the client wrote as its error, when it wrote something.
    pub(crate) fn client_error(&self) -> Option<&str> {
        match self {
            Self::Failed { client_error } if !client_error.is_empty() => Some(client_error),
            Self::Failed { .. }
            | Self::NoClient
            | Self::NoNamedClient { .. }
            | Self::TimedOut
            | Self::TooMuchOutput
            | Self::NotUnderstood
            | Self::RefusedName => None,
        }
    }
}

/// Returns what the environment variable that names the client does when its value is `program`.
fn named_client(program: &str) -> String {
    if program.is_empty() { "is set but names no program".to_owned() } else { format!("names the program {program}") }
}
