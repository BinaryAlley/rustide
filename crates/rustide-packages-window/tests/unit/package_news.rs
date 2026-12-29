//! Tests for [`PackageNews`].

use rustide_host_protocol::PackageDeprecation;

use super::*;

/// Returns the news that `stable` is the latest release and `latest` the latest version of all.
fn news(stable: Option<&str>, latest: Option<&str>) -> PackageNews {
    PackageNews { latest_stable_version: stable.map(str::to_owned), latest_version: latest.map(str::to_owned), ..PackageNews::default() }
}

/// Covers NUGET-047: of what several sources know the higher version counts, by its numbers and not by its letters, whichever source is asked first.
#[test]
fn merge_when_two_sources_know_different_versions_should_keep_the_higher_ones() {
    // Arrange
    let (first, second) = (news(Some("1.9.0"), Some("2.0.0-beta.2")), news(Some("1.10.0"), None));

    for (mut merged, other) in [(first.clone(), second.clone()), (second, first)] {
        // Act
        merged.merge(other);

        // Assert
        assert_eq!(merged, news(Some("1.10.0"), Some("2.0.0-beta.2")));
    }
}

/// Covers NUGET-004: one source that knows a warning is enough.
#[test]
fn merge_when_only_the_other_source_warns_should_warn() {
    // Arrange
    let mut merged = PackageNews::default();
    let deprecation = Some(PackageDeprecation { reasons: Vec::new(), message: None, alternative: None });

    // Act
    merged.merge(PackageNews { deprecation, ..PackageNews::default() });

    // Assert
    assert!(merged.has_warning());
    assert!(!PackageNews::default().has_warning());
}

/// Covers NUGET-014: only a higher version is an update, and one before a release only when it is wanted.
#[test]
fn update_of_when_versions_differ_should_name_only_a_higher_one() {
    // Arrange
    let known = news(Some("1.2.0"), Some("2.0.0-beta.1"));
    let cases = [("1.0.0", false, Some("1.2.0")), ("1.2.0", false, None), ("1.3.0", false, None), ("1.2.0", true, Some("2.0.0-beta.1")), ("2.0.0", true, None)];

    for (installed, should_include_prerelease, expected) in cases {
        // Act
        let update = known.update_of(installed, should_include_prerelease);

        // Assert
        assert_eq!(update, expected, "{installed}, {should_include_prerelease}");
    }
}
