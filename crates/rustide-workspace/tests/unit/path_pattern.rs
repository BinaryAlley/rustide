//! Unit tests for [`PathPattern`].

use std::path::Path;

use proptest::{collection, prelude::*};

use crate::path_pattern::{PathPattern, path_names};

/// Returns whether `pattern`, of a project in `/Solutions/Sample`, matches the file at `path`.
fn matches(pattern: &str, path: &str) -> bool {
    let folder = path_names(Path::new("/Solutions/Sample"));
    PathPattern::new(pattern, &folder).is_some_and(|pattern| pattern.matches(&path_names(Path::new(path))))
}

/// Covers FILEOP-012: the patterns as projects write them, with either separator, doubled ones, and paths that leave the project's folder.
#[test]
fn matches_when_patterns_differ_should_follow_their_characters() {
    // Arrange
    let cases = [
        ("**/*.cs", "/Solutions/Sample/Order.cs", true),
        ("**/*.cs", "/Solutions/Sample/Deep/Deeper/Order.cs", true),
        ("**/*.cs", "/Solutions/Sample/Order.csx", false),
        ("**/*.cs", "/Solutions/Other/Order.cs", false),
        ("*.cs", "/Solutions/Sample/Deep/Order.cs", false),
        ("bin\\/**", "/Solutions/Sample/bin/Debug/Order.cs", true),
        ("bin\\/**", "/Solutions/Sample/bin", false),
        ("bin\\/**", "/Solutions/Sample/binary/Order.cs", false),
        ("**/.*/**", "/Solutions/Sample/Deep/.git/hooks/commit", true),
        ("**/.*/**", "/Solutions/Sample/.gitignore", false),
        ("**/*.*", "/Solutions/Sample/README", true),
        ("**/*.*proj", "/Solutions/Sample/Sample.csproj", true),
        ("Order.cs", "/solutions/sample/ORDER.CS", true),
        ("./Order.cs", "/Solutions/Sample/Order.cs", true),
        ("..\\Shared\\**\\*.cs", "/Solutions/Shared/Deep/Order.cs", true),
        ("/Elsewhere/*.cs", "/Elsewhere/Order.cs", true),
        ("Line?.cs", "/Solutions/Sample/Line1.cs", true),
        ("Line?.cs", "/Solutions/Sample/Line.cs", false),
        ("*a*b*.cs", "/Solutions/Sample/xaybz.cs", true),
        ("*a*b*.cs", "/Solutions/Sample/xbya.cs", false),
        ("", "/Solutions/Sample/Order.cs", false),
        ("  ", "/Solutions/Sample/Order.cs", false),
    ];

    for (pattern, path, expected) in cases {
        // Act
        let is_match = matches(pattern, path);

        // Assert
        assert_eq!(is_match, expected, "pattern: {pattern:?}, path: {path}");
    }
}

#[test]
fn matches_when_a_pattern_has_a_drive_should_not_resolve_it_against_the_folder() {
    // Arrange
    let folder = path_names(Path::new("C:/Solutions/Sample"));
    let pattern = PathPattern::new("C:\\Solutions\\Sample\\bin\\**", &folder).expect("the pattern is not empty");

    // Act
    let is_match = pattern.matches(&path_names(Path::new("C:/Solutions/Sample/bin/Order.cs")));

    // Assert
    assert!(is_match);
}

proptest! {
    /// Each sample name is one that its own pattern takes, which is what tells a folder that is left out from one that is not.
    #[test]
    fn sample_name_when_called_should_be_taken_by_the_pattern(
        folders in collection::vec("[a-c*?]{1,4}", 0..=3),
        name in "[a-c*?.]{1,8}",
    ) {
        // Arrange
        prop_assume!(name != "." && name != "..");
        let text = folders.iter().map(String::as_str).chain([name.as_str()]).collect::<Vec<_>>().join("/");
        let pattern = PathPattern::new(&text, &[]).expect("the pattern is not empty");
        let sample = pattern.sample_name();

        // Act
        let path: Vec<String> = folders.iter().filter(|folder| *folder != "**").map(|folder| folder.replace(['*', '?'], "_")).chain([sample]).collect();

        // Assert
        prop_assert!(pattern.matches(&path), "pattern: {}, path: {:?}", text, path);
    }

    /// Covers AGENTS.md rule 24: whatever a project file says, matching ends.
    #[test]
    fn matches_when_given_any_pattern_and_path_should_end(pattern in "[a/\\\\*?.]{0,64}", path in "[a/\\\\.]{0,64}") {
        // Act
        let is_match = matches(&pattern, &path);

        // Assert
        prop_assert!(!is_match || !pattern.trim().is_empty());
    }
}
