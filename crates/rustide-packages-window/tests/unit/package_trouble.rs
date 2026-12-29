//! Unit tests for [`PackageTrouble`].

use rustide_host_protocol::{PackageFailure, PackageSourceTrouble};

use crate::package_trouble::PackageTrouble;

/// Covers NUGET-038, NUGET-046, NUGET-048 and NUGET-049: each trouble has a sentence of its own, with what the user needs to know to help.
#[test]
fn to_string_when_something_failed_should_say_why() {
    // Arrange
    let source = |trouble| PackageFailure::Source { trouble, message: "River said no.".to_owned() };
    let sdk = |requested_version| PackageFailure::NoSdk { requested_version, global_json_path: None };
    let cases = [
        (PackageTrouble::NotAllowed("Ask the user.".to_owned()), "Ask the user."),
        (PackageTrouble::HostStopped("it is gone".to_owned()), "it is gone"),
        (PackageTrouble::Cancelled, "canceled"),
        (PackageTrouble::Misunderstood, "does not fit"),
        (PackageTrouble::NotFound, "No package source"),
        (PackageTrouble::Failed(sdk(Some("9.0.100".to_owned()))), "9.0.100"),
        (PackageTrouble::Failed(sdk(None)), "no .NET SDK"),
        (PackageTrouble::Failed(PackageFailure::SdkBroughtAlong { global_json_path: "C:/Shop/global.json".to_owned() }), "C:/Shop/global.json"),
        (PackageTrouble::Failed(PackageFailure::UnknownSource), "not in the NuGet configuration"),
        (PackageTrouble::Failed(PackageFailure::NotMapped), "maps"),
        (PackageTrouble::Failed(source(PackageSourceTrouble::TimedOut)), "in time. River said no."),
        (PackageTrouble::Failed(source(PackageSourceTrouble::Unreachable)), "reached"),
        (PackageTrouble::Failed(source(PackageSourceTrouble::NeedsSigningIn)), "account"),
        (PackageTrouble::Failed(source(PackageSourceTrouble::NotOffered)), "does not offer"),
        (PackageTrouble::Failed(source(PackageSourceTrouble::InvalidAnswer)), "makes no sense"),
        (PackageTrouble::Failed(PackageFailure::Failed { message: "NU1000".to_owned() }), "NU1000"),
    ];

    for (trouble, expected) in cases {
        // Act
        let text = trouble.to_string();

        // Assert
        assert!(text.contains(expected), "{text}");
        assert_eq!(trouble.is_refusal(), matches!(trouble, PackageTrouble::NotAllowed(_)));
    }
}
