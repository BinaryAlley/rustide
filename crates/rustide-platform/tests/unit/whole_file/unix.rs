//! Unit tests for saves with the temporary file in a folder that does not give files what the folder of the saved file gives them.

use std::{fs, io, path::PathBuf};

use rustix::fs::{XattrFlags, getxattr, setxattr};
use tempfile::TempDir;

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

/// Returns an access list as Linux keeps it, with which the user 12345 may read and write besides the owner.
fn access_list() -> Vec<u8> {
    let entries: [(u16, u16, u32); 5] = [(1, 7, u32::MAX), (2, 6, 12_345), (4, 5, u32::MAX), (16, 7, u32::MAX), (32, 0, u32::MAX)];
    let mut list = 2_u32.to_le_bytes().to_vec();
    for (kind, permissions, user) in entries {
        list.extend_from_slice(&kind.to_le_bytes());
        list.extend_from_slice(&permissions.to_le_bytes());
        list.extend_from_slice(&user.to_le_bytes());
    }
    list
}

/// Covers FILECMD-044: the access list that a folder has for the files in it counts for a saved file too, whether it is new or was there.
#[test]
fn write_whole_file_through_when_the_folder_has_an_access_list_for_its_files_should_make_the_file_as_the_folder_does() {
    // Arrange
    let (_root, saves, inner) = folders().expect("the folders can be created");
    // Not every disk has access lists, and then there is nothing to lose.
    let has_list = setxattr(&inner, "system.posix_acl_default", &access_list(), XattrFlags::empty()).is_ok();
    let path = inner.join("notes.txt");

    for text in ["new", "another text"] {
        // Act
        let outcome = write_whole_file_through(&saves, &path, text.as_bytes());

        // Assert
        assert!(outcome.is_ok(), "{outcome:?}");
        assert_eq!(getxattr(&path, "system.posix_acl_access", &mut [0_u8; 256]).is_ok(), has_list, "{text}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some(text));
        assert_eq!(fs::read_dir(saves.path()).map(Iterator::count).ok(), Some(0), "{text}");
    }
}
