//! Unit tests for [`FilesToSearch`].

use std::{fs, path::PathBuf, sync::Arc};

use rustide_text::{TextSnapshot, TextVersion};
use tempfile::TempDir;

use crate::{
    file_to_search::TextSource,
    file_types::FileTypes,
    files_to_search::{FileListing, FilesToSearch},
};

/// Covers FINDFILES-011 and FINDFILES-041: each file comes once, in order, with the text of the editor when it has one.
#[test]
fn into_ordered_when_files_are_open_should_take_their_text_from_the_editor() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let path = |name: &str| root.path().join(name);
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::write(path(name), "").expect("the file can be written");
    }
    let listed = vec![path("c.txt"), path("other").join("..").join("a.txt"), path("b.txt"), path("c.txt")];
    let documents = vec![(path("b.txt"), Some(TextSnapshot::new("open", TextVersion::default()))), (path("c.txt"), None)];

    for listing in [FileListing::Files(listed), FileListing::Folder(root.path().to_path_buf())] {
        let files = FilesToSearch { listing, file_types: FileTypes::DEFAULT, has_subfolders: true, solution_folder: None, documents: documents.clone() };

        // Act
        let ordered: Vec<(PathBuf, bool)> = files
            .into_ordered(&Arc::default())
            .map(|file| (file.path, matches!(file.source, TextSource::Document(text) if text.to_text() == "open")))
            .collect();

        // Assert
        assert_eq!(ordered, [(path("a.txt"), false), (path("b.txt"), true), (path("c.txt"), false)], "a document that is still loading is read from the disk");
    }
}
