//! The [`PackageTrouble`] type.

use std::fmt;

use rustide_host_protocol::{PackageFailure, PackageSourceTrouble};

/// Why something about packages is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PackageTrouble {
    /// Who asked may not ask a source, for the reason in the sentence.
    NotAllowed(String),
    /// The host for packages could not be started, has stopped or says nothing (NUGET-046).
    HostStopped(String),
    /// The host says why it failed.
    Failed(PackageFailure),
    /// Nobody needed the answer any more, so none came.
    Cancelled,
    /// The host has answered something else than what was asked.
    Misunderstood,
    /// None of the places that were asked has the package.
    NotFound,
}

impl PackageTrouble {
    /// Returns whether the trouble lies with nobody but whoever asked, so that somebody else can get an answer.
    pub(crate) const fn is_refusal(&self) -> bool {
        matches!(self, Self::NotAllowed(_))
    }
}

impl fmt::Display for PackageTrouble {
    /// Writes the trouble as a sentence for the user. The words of NuGet stay as they are.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAllowed(refusal) => formatter.write_str(refusal),
            Self::HostStopped(reason) => write!(formatter, "The process that asks about packages does not run: {reason}. Refresh starts it again."),
            Self::Failed(failure) => write_failure(failure, formatter),
            Self::Cancelled => formatter.write_str("This was canceled."),
            Self::Misunderstood => formatter.write_str("The process that asks about packages gave an answer that does not fit."),
            Self::NotFound => formatter.write_str("No package source has this package."),
        }
    }
}

/// Writes why the host failed as a sentence.
fn write_failure(failure: &PackageFailure, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match failure {
        PackageFailure::NoSdk { requested_version: Some(version), .. } => {
            write!(formatter, "The packages cannot be shown, because the .NET SDK {version} that the solution asks for is not installed.")
        }
        PackageFailure::NoSdk { requested_version: None, .. } => formatter.write_str("The packages cannot be shown, because no .NET SDK was found."),
        PackageFailure::SdkBroughtAlong { global_json_path } => {
            write!(
                formatter,
                "The packages cannot be shown, because {global_json_path} chooses a .NET SDK that the solution brings along, which Rustide does not run for this."
            )
        }
        PackageFailure::UnknownSource => formatter.write_str("This package source is not in the NuGet configuration any more."),
        PackageFailure::NotMapped => formatter.write_str("The NuGet configuration maps this package to other sources."),
        PackageFailure::Source { trouble, message } => {
            let said = match trouble {
                PackageSourceTrouble::TimedOut => "The package source did not answer in time.",
                PackageSourceTrouble::Unreachable => "The package source cannot be reached.",
                PackageSourceTrouble::NeedsSigningIn => "The package source wants an account, or another one than the NuGet configuration has.",
                PackageSourceTrouble::NotOffered => "The package source does not offer this.",
                PackageSourceTrouble::InvalidAnswer => "The package source gave an answer that makes no sense.",
            };
            if message.is_empty() { formatter.write_str(said) } else { write!(formatter, "{said} {message}") }
        }
        PackageFailure::Failed { message } => formatter.write_str(message),
    }
}

#[cfg(test)]
#[path = "../tests/unit/package_trouble.rs"]
mod tests;
