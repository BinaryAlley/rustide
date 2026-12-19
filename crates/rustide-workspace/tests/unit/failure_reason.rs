//! Unit tests for [`FailureReason`].

use std::{
    fs,
    io::{self, ErrorKind},
};

use crate::FailureReason;

/// Covers FILEOP-180: the reasons that have a text of their own, among them those that a test cannot cause on a real disk, such as a full one.
#[test]
fn of_when_the_operating_system_reports_an_error_should_tell_the_reasons_apart() {
    // Arrange
    let cases = [
        (ErrorKind::PermissionDenied, FailureReason::NoPermission),
        (ErrorKind::ReadOnlyFilesystem, FailureReason::WriteProtected),
        (ErrorKind::NotFound, FailureReason::Gone),
        (ErrorKind::InvalidFilename, FailureReason::PathTooLong),
        (ErrorKind::StorageFull, FailureReason::NoSpace),
        (ErrorKind::QuotaExceeded, FailureReason::NoSpace),
        (ErrorKind::HostUnreachable, FailureReason::Unreachable),
        (ErrorKind::NetworkUnreachable, FailureReason::Unreachable),
        (ErrorKind::ResourceBusy, FailureReason::InUse),
        (ErrorKind::Other, FailureReason::Unknown),
    ];

    for (kind, expected) in cases {
        // Act
        let reason = FailureReason::of(&io::Error::from(kind));

        // Assert
        assert_eq!(reason, expected, "case: {kind:?}");
    }
}

#[test]
fn of_when_a_folder_is_missing_should_say_that_it_is_gone() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let error = fs::read(folder.path().join("missing").join("Order.cs")).expect_err("nothing is there");

    // Act
    let reason = FailureReason::of(&error);

    // Assert
    assert_eq!(reason, FailureReason::Gone);
}
