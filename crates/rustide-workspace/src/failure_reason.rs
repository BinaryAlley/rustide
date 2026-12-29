//! The [`FailureReason`] type.

use std::{
    fmt,
    io::{self, ErrorKind},
};

/// The errors that Windows reports for a file that another program uses: a sharing violation and a lock violation. [`ErrorKind`] does not tell them apart from
/// others, and no other system that Rustide runs on gives these numbers for an operation on files.
const USED_BY_ANOTHER_PROGRAM: [i32; 2] = [32, 33];

/// What each kind of error stands for that [`FailureReason`] has words for.
const REASONS: [(ErrorKind, FailureReason); 15] = [
    (ErrorKind::ResourceBusy, FailureReason::InUse),
    (ErrorKind::ExecutableFileBusy, FailureReason::InUse),
    (ErrorKind::PermissionDenied, FailureReason::NoPermission),
    (ErrorKind::ReadOnlyFilesystem, FailureReason::WriteProtected),
    (ErrorKind::NotFound, FailureReason::Gone),
    (ErrorKind::NotADirectory, FailureReason::Gone),
    (ErrorKind::InvalidFilename, FailureReason::PathTooLong),
    (ErrorKind::StorageFull, FailureReason::NoSpace),
    (ErrorKind::QuotaExceeded, FailureReason::NoSpace),
    (ErrorKind::FileTooLarge, FailureReason::NoSpace),
    (ErrorKind::HostUnreachable, FailureReason::Unreachable),
    (ErrorKind::NetworkUnreachable, FailureReason::Unreachable),
    (ErrorKind::NetworkDown, FailureReason::Unreachable),
    (ErrorKind::StaleNetworkFileHandle, FailureReason::Unreachable),
    (ErrorKind::TimedOut, FailureReason::Unreachable),
];

/// Why an operation on files failed, as far as Rustide has words of its own for it (FILEOP-180). Its text is the part of a sentence that follows a colon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FailureReason {
    /// Another program uses the file.
    InUse,
    /// A folder may not be changed: another program uses something in it, or the user may not do it. Windows does not tell these apart (FILEOP-181).
    InUseOrNoPermission,
    /// The user may not do it.
    NoPermission,
    /// The disk can only be read.
    WriteProtected,
    /// The file or folder is not there any more.
    Gone,
    /// The path is longer than the system allows, or has a name the system does not allow.
    PathTooLong,
    /// The disk is full, or the user's part of it.
    NoSpace,
    /// The drive does not answer, such as one on the network.
    Unreachable,
    /// Anything else, which only the log says.
    Unknown,
}

impl FailureReason {
    /// Returns the reason that `error`, which the operating system reported, stands for.
    pub fn of(error: &io::Error) -> Self {
        if error.raw_os_error().is_some_and(|number| USED_BY_ANOTHER_PROGRAM.contains(&number)) {
            return Self::InUse;
        }
        REASONS.iter().find(|(kind, _)| *kind == error.kind()).map_or(Self::Unknown, |(_, reason)| *reason)
    }
}

impl fmt::Display for FailureReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InUse => "another program is using it",
            Self::InUseOrNoPermission => "something in it is in use, or you have no permission for it",
            Self::NoPermission => "you have no permission for it",
            Self::WriteProtected => "the disk is write-protected",
            Self::Gone => "its folder is gone",
            Self::PathTooLong => "the path is too long for this system",
            Self::NoSpace => "no space is left on the disk",
            Self::Unreachable => "the drive cannot be reached",
            Self::Unknown => "the system did not allow it",
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/failure_reason.rs"]
mod tests;
