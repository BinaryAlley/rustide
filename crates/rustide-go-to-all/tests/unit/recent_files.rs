//! Unit tests for [`RecentFiles`].

use std::path::Path;

use super::{MAXIMUM_COUNT, RecentFiles};

/// Returns the names in `files` without `active`.
fn names(files: &RecentFiles, active: Option<&str>) -> Vec<String> {
    files.without(active.map(Path::new)).map(|path| path.display().to_string()).collect()
}

/// Covers GOTOALL-005.
#[test]
fn note_when_a_file_is_opened_again_should_put_it_first_once() {
    // Arrange
    let mut files = RecentFiles::default();

    // Act
    for name in ["a.cs", "b.cs", "a.cs", "a.cs", "c.cs"] {
        files.note(Path::new(name));
    }

    // Assert
    assert_eq!(names(&files, None), ["c.cs", "a.cs", "b.cs"]);
    assert_eq!(names(&files, Some("c.cs")), ["a.cs", "b.cs"]);
    files.clear();
    assert_eq!(names(&files, None), Vec::<String>::new());
}

#[test]
fn note_when_there_are_very_many_files_should_forget_the_oldest() {
    // Arrange
    let mut files = RecentFiles::default();

    // Act
    for number in 0..=MAXIMUM_COUNT {
        files.note(Path::new(&number.to_string()));
    }

    // Assert
    let kept = names(&files, None);
    assert_eq!(kept.len(), MAXIMUM_COUNT);
    assert!(!kept.contains(&"0".to_owned()));
}
