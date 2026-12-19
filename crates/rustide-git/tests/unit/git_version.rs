//! Unit tests for [`GitVersion`].

use crate::GitVersion;

#[test]
fn parse_when_git_says_its_version_should_return_it() {
    // Arrange
    let cases = [
        ("git version 2.50.1", "2.50.1"),
        ("git version 2.50.1.windows.1\r\n", "2.50.1"),
        ("git version 2.39.5 (Apple Git-154)\n", "2.39.5"),
        ("git version 2.47.0-rc1", "2.47.0"),
        ("git version 2.51.0.345.gabcdef12", "2.51.0"),
        ("git version 3.0", "3.0.0"),
        ("git version 2.35.GIT", "2.35.0"),
    ];

    for (text, expected) in cases {
        // Act
        let version = GitVersion::parse(text);

        // Assert
        assert_eq!(version.map(|version| version.to_string()).as_deref(), Some(expected), "case: {text:?}");
    }
}

#[test]
fn parse_when_the_text_is_no_version_should_return_none() {
    // Arrange
    let cases = [
        "",
        "git version",
        "git version unknown",
        "2.50.1",
        "git version 2",
        "git version -2.50.1",
        "git version 99999999999999999999.1.0",
        "svn, version 1.14.2",
    ];

    for text in cases {
        // Act
        let version = GitVersion::parse(text);

        // Assert
        assert_eq!(version, None, "case: {text:?}");
    }
}

/// Covers GITBASE-004: numbers are compared, not texts.
#[test]
fn cmp_when_versions_differ_should_order_them_by_their_numbers() {
    // Arrange
    let versions = ["git version 2.9.10", "git version 2.10.0", "git version 2.10.2", "git version 10.0.0"].map(GitVersion::parse);

    // Act
    let is_ordered = versions.is_sorted_by(|earlier, later| earlier < later);

    // Assert
    assert!(versions.iter().all(Option::is_some), "{versions:?}");
    assert!(is_ordered, "{versions:?}");
}

/// Covers the requirement that a Git of the last five years works (specs/git/shared-behavior.md): version 2.35 is from January 2022.
#[test]
fn minimum_when_compared_with_a_five_year_old_git_should_not_be_newer() {
    // Arrange
    let five_years_old = GitVersion::parse("git version 2.35.0").expect("it is a version");

    // Act
    let is_enough = five_years_old >= GitVersion::MINIMUM;

    // Assert
    assert!(is_enough, "needed: {}", GitVersion::MINIMUM);
}
