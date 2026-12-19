//! The [`BuildEnding`] type.

use rustide_host_protocol::BuildSolutionResponse;

/// Why a build is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BuildEnding {
    /// The process that builds said so, and how it went.
    Reported(BuildSolutionResponse),
    /// The build was cancelled, and its process ended by force or was never asked to build.
    Cancelled,
    /// The process that builds could not be started or ended unexpectedly, for a reason that people can read (BUILDBASE-022).
    Broken(String),
}
