//! Unit tests for [`PackageVersionNumber`].

use crate::package_version_number::{PackageVersionNumber, is_higher};

/// Covers NUGET-047 and NUGET-051: which version is the higher one goes by the rules for the versions of packages.
#[test]
fn is_higher_when_versions_differ_should_follow_the_rules_of_packages() {
    // Arrange
    let ascending =
        ["", "0.9", "1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta.2", "1.0.0-Beta.11", "1.0.0", "1.0.0.1", "1.2", "1.10", "2.0-rc"];

    for pair in ascending.windows(2) {
        let [lower, higher] = pair else { continue };

        // Act
        let (is_rising, is_falling) = (is_higher(higher, lower), is_higher(lower, higher));

        // Assert
        assert!(is_rising && !is_falling, "{lower} and {higher}");
    }
}

/// Covers NUGET-047: versions that differ only in what does not count are the same.
#[test]
fn is_higher_when_versions_mean_the_same_should_be_false() {
    // Arrange
    let pairs = [("1.0", "1.0.0"), ("1.0.0+build.5", "1.0.0"), ("1.0.0-RC", "1.0.0-rc"), ("[1.0,2.0)", "1.*")];

    for (first, second) in pairs {
        // Act
        let either = is_higher(first, second) || is_higher(second, first);

        // Assert
        assert!(!either, "{first} and {second}");
    }
}

/// Covers NUGET-070: only one plain version is a version.
#[test]
fn parse_when_the_text_is_no_plain_version_should_return_none() {
    // Arrange
    let texts = ["", " 1.0", "1.", "1.2.3.4.5", "1.*", "[1.0]", "1.0-", "1.0-a..b", "1.0+", "+1", "-1", "99999999999999999999999", "1.0-\u{202e}a", "one"];

    for text in texts {
        // Act
        let version = PackageVersionNumber::parse(text);

        // Assert
        assert_eq!(version, None, "{text}");
    }
}
