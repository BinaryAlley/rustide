//! Unit tests for [`PackageObstacle`].

use crate::PackageObstacle;

/// Covers NUGET-057: how the wire names each case.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (PackageObstacle::FromSdk, r#""fromSdk""#),
        (PackageObstacle::CentralVersions, r#""centralVersions""#),
        (PackageObstacle::VersionRange, r#""versionRange""#),
        (PackageObstacle::SomeFrameworks, r#""someFrameworks""#),
    ];

    for (obstacle, expected) in cases {
        // Act
        let json = serde_json::to_string(&obstacle).expect("an obstacle always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<PackageObstacle>(&json).expect("serialized output always deserializes"), obstacle);
    }
}

/// Covers NUGET-057: a case that this version does not know is no case.
#[test]
fn deserialize_when_the_case_is_unknown_should_fail() {
    // Act
    let result = serde_json::from_str::<PackageObstacle>(r#""somethingElse""#);

    // Assert
    let error = result.expect_err("an unknown case must be rejected");
    assert!(error.to_string().contains("somethingElse"), "unexpected error: {error}");
}
