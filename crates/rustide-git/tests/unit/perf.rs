//! Unit tests for [`measure_state_takeover`].

use std::path::Path;

use crate::{ChangeKind, ChangeSection, ChangedFile, RepositoryPath, measure_state_takeover};

/// Returns a modified file at `path` in the section of changes.
fn modified(path: &str) -> ChangedFile {
    ChangedFile { path: RepositoryPath::from_bytes(path.as_bytes().to_vec()), old_path: None, section: ChangeSection::Changes, kind: ChangeKind::Modified }
}

#[test]
fn measure_state_takeover_when_files_are_changed_should_count_the_rows_and_return_finite_times() {
    // Arrange
    let files = vec![modified("src/a.cs"), modified("src/sub/b.cs"), modified("src/sub/deep/c.cs"), modified("docs/readme.md")];

    // Act
    let work = measure_state_takeover(Path::new("repo"), files);

    // Assert
    assert!(work.visible_rows >= 5, "the repository row, the folders and the files are visible: {work:?}");
    assert!(work.tree_build_ms.is_finite() && work.tree_build_ms >= 0.0, "{work:?}");
    assert!(work.follow_trees_ms.is_finite() && work.follow_trees_ms >= 0.0, "{work:?}");
    assert!(work.row_sources_ms.is_finite() && work.row_sources_ms >= 0.0, "{work:?}");
}

#[test]
fn measure_state_takeover_when_there_are_no_files_should_show_no_rows() {
    // Arrange
    let files = Vec::new();

    // Act
    let work = measure_state_takeover(Path::new("repo"), files);

    // Assert
    assert_eq!(work.visible_rows, 0);
    assert!(work.tree_build_ms.is_finite() && work.follow_trees_ms.is_finite() && work.row_sources_ms.is_finite(), "{work:?}");
}

#[test]
fn measure_state_takeover_when_files_are_in_other_sections_should_count_only_visible_rows() {
    // Arrange
    let mut staged = modified("src/staged.cs");
    staged.section = ChangeSection::Staged;
    let files = vec![modified("src/changed.cs"), staged];

    // Act
    let work = measure_state_takeover(Path::new("repo"), files);

    // Assert
    assert!(work.visible_rows >= 4, "two repository rows and two file rows at least: {work:?}");
}
