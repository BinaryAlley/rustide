//! Unit tests for saves with the temporary file in a folder that does not give files what the folder of the saved file gives them.

use std::{
    fs::{self, File},
    io,
    os::windows::fs::MetadataExt as _,
    path::{Path, PathBuf},
    process::Command,
};

use tempfile::TempDir;
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_COMPRESSED;

use super::open_without_writers;
use crate::{SavesFolder, write_whole_file, write_whole_file_through};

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

/// Covers FILECMD-038 and FILECMD-052: a name behind a colon is that of a part of a file. Nothing is written there, whoever saves, and nothing stays of the
/// save: no temporary file, no empty file and no hidden part.
#[test]
fn write_whole_file_when_the_name_is_that_of_a_part_of_a_file_should_leave_nothing_behind() {
    for name in ["there.txt:hidden", "new.txt:hidden", "new.txt::$DATA", "there.txt:hidden:$DATA"] {
        for is_through_folder in [false, true] {
            // Arrange
            let (_root, saves, inner) = folders().expect("the folders can be created");
            fs::write(inner.join("there.txt"), "theirs").expect("the file can be written");
            let path = inner.join(name);

            // Act
            let outcome = if is_through_folder { write_whole_file_through(&saves, &path, b"new") } else { write_whole_file(&path, b"new") };

            // Assert
            assert_eq!(outcome.err().map(|error| error.kind()), Some(io::ErrorKind::InvalidFilename), "{name}, {is_through_folder}");
            assert_eq!((entry_count(saves.path()), entry_count(&inner)), (Some(0), Some(1)), "{name}, {is_through_folder}");
            assert_eq!(fs::read_to_string(inner.join("there.txt")).ok().as_deref(), Some("theirs"), "{name}, {is_through_folder}");
            assert!(fs::read(inner.join("there.txt:hidden")).is_err(), "{name}, {is_through_folder}");
        }
    }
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

/// Covers FILECMD-042 and FINDFILES-057: while the file is open like that nobody can write it, everybody can read it, and another file can take its place.
#[test]
fn open_without_writers_when_it_lives_should_refuse_writers_and_let_another_file_take_the_place() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (target, new) = (folder.path().join("notes.txt"), folder.path().join("new.txt"));
    fs::write(&target, "old").expect("the file can be written");
    fs::write(&new, "new").expect("the file can be written");

    // Act
    let held = open_without_writers(&target);
    let written = fs::write(&target, "somebody else's");
    let read = fs::read_to_string(&target);
    let renamed = fs::rename(&new, &target);
    let after = fs::read_to_string(&target);
    drop(held);

    // Assert
    assert!(written.is_err() && renamed.is_ok(), "{written:?}, {renamed:?}");
    assert_eq!((read.ok().as_deref(), after.ok().as_deref()), (Some("old"), Some("new")));
}

/// Covers FINDFILES-057: a file that another program has open for writing can be opened all the same.
#[test]
fn open_without_writers_when_somebody_writes_already_should_open_the_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let target = folder.path().join("notes.txt");
    fs::write(&target, "old").expect("the file can be written");
    let writer = File::options().append(true).open(&target).expect("the file can be opened");

    // Act
    let opened = open_without_writers(&target);

    // Assert
    assert!(opened.is_ok(), "{opened:?}");
    drop(writer);
}
