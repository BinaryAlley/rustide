//! Unit tests for [`crate::changes_rows`]: the paths of the files in a repository.

use std::path::{Path, PathBuf};

use crate::{RepositoryPath, changes_rows::absolute_os_path};

/// Covers COMPARE-036 and INHERIT-009: the language services know a file by the text of its path, so the path from Git is written as this system writes it.
#[test]
fn absolute_os_path_when_git_names_a_file_in_folders_should_be_written_as_the_system_writes_it() {
    // Arrange
    let top_folder: PathBuf = ["work", "garden"].iter().collect();
    let place = RepositoryPath::from_bytes(b"src/Core/Bed.cs".to_vec());

    // Act
    let path = absolute_os_path(&top_folder, &place);

    // Assert: two paths are equal whatever stands between their folders, so their texts are compared.
    let expected: PathBuf = ["work", "garden", "src", "Core", "Bed.cs"].iter().collect();
    assert_eq!(path.as_deref().map(Path::as_os_str), Some(expected.as_os_str()));
}
