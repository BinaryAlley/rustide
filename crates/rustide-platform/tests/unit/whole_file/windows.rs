//! Unit tests for saves with the temporary file in a folder that does not give files what the folder of the saved file gives them.

use std::{
    fs, io,
    os::windows::fs::MetadataExt as _,
    path::{Path, PathBuf},
    process::Command,
};

use tempfile::TempDir;
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_COMPRESSED;

use crate::{SavesFolder, write_whole_file_through};

/// Returns a folder with the folder `inner` for files and the folder for temporary files, which is returned too, with the path of `inner`.
///
/// # Errors
///
/// Returns why one could not be created.
fn folders() -> io::Result<(TempDir, SavesFolder, PathBuf)> {
    let root = tempfile::tempdir()?;
    let (saves, inner) = (root.path().join(".rt").join("saves"), root.path().join("inner"));
    fs::create_dir_all(&saves)?;
    fs::create_dir_all(&inner)?;
    let folder = SavesFolder::new(root.path(), &saves);
    Ok((root, folder, inner))
}

/// Runs `program` of Windows on `path` with `arguments`, and returns whether it succeeded.
fn run(program: &str, path: &Path, arguments: &[&str]) -> bool {
    Command::new(program).arg(path).args(arguments).output().is_ok_and(|output| output.status.success())
}

/// Returns how many entries the folder at `path` has.
fn entry_count(path: &Path) -> Option<usize> {
    fs::read_dir(path).map(Iterator::count).ok()
}

/// Covers FILECMD-044: nobody can give a file the access rights of a folder whose rights they may not read, but the system does when the file is made there.
#[test]
fn write_whole_file_through_when_the_rights_of_the_folder_cannot_be_read_should_save_and_leave_nothing() {
    // Arrange
    let (_root, saves, inner) = folders().expect("the folders can be created");
    // The owner of a folder may read its rights in any case, unless an entry for "the owner" says otherwise.
    let is_closed = run("icacls", &inner, &["/inheritance:r", "/grant", "*S-1-3-4:(RD,WD,AD,REA,WEA,X,DC,RA,WA,S,WDAC)"]);
    assert!(is_closed, "the rights of the folder can be changed");

    // Act
    let outcome = write_whole_file_through(&saves, &inner.join("new.txt"), b"new");

    // Assert
    assert!(outcome.is_ok(), "{outcome:?}");
    assert_eq!(fs::read_to_string(inner.join("new.txt")).ok().as_deref(), Some("new"));
    assert_eq!((entry_count(saves.path()), entry_count(&inner)), (Some(0), Some(1)));
}

/// Covers FILECMD-044: a file in a folder that Windows compresses is compressed, whether it is new or was there.
#[test]
fn write_whole_file_through_when_the_folder_is_compressed_should_make_the_file_as_the_folder_does() {
    // Arrange
    let (_root, saves, inner) = folders().expect("the folders can be created");
    // Not every disk can do this, and then there is nothing to lose.
    let is_compressed = Command::new("compact").arg("/c").arg(&inner).output().is_ok_and(|output| output.status.success());
    let attribute = |path: &Path| fs::metadata(path).map_or(0, |metadata| metadata.file_attributes() & FILE_ATTRIBUTE_COMPRESSED);
    let wanted = attribute(&inner);
    assert_eq!(is_compressed, wanted != 0);

    for text in ["new", "another text"] {
        // Act
        let outcome = write_whole_file_through(&saves, &inner.join("notes.txt"), text.as_bytes());

        // Assert
        assert!(outcome.is_ok(), "{outcome:?}");
        assert_eq!(attribute(&inner.join("notes.txt")), wanted, "{text}");
        assert_eq!(fs::read_to_string(inner.join("notes.txt")).ok().as_deref(), Some(text));
        assert_eq!(entry_count(saves.path()), Some(0), "{text}");
    }
}
