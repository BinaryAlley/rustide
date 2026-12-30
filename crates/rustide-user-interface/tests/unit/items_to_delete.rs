//! Unit tests for [`FoundEntry`]. What [`ItemsToDelete`] finds is tested with [`crate::delete_items`].

use std::sync::atomic::AtomicBool;

use rustide_testkit::link_folder;
use tempfile::TempDir;

use super::*;

/// Returns the names of `entries`, from the folder `folder` on and with `/`.
fn names(folder: &TempDir, entries: &[FoundEntry]) -> Vec<String> {
    let name = |entry: &FoundEntry| entry.path().strip_prefix(folder.path()).map(|path| path.to_string_lossy().replace('\\', "/"));
    entries.iter().map(|entry| name(entry).unwrap_or_default()).collect()
}

/// Covers FILEOP-050 and FILEOP-056: everything below a folder is found, itself first, and a link is one entry whose folder is not looked into.
#[test]
fn all_at_when_a_folder_holds_a_link_should_not_follow_it() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    for name in ["data/deep", "elsewhere"] {
        fs::create_dir_all(folder.path().join(name)).expect("the folder can be made");
    }
    for name in ["data/b.txt", "data/deep/a.txt", "elsewhere/kept.txt"] {
        fs::write(folder.path().join(name), name).expect("the file can be written");
    }
    link_folder(&folder.path().join("elsewhere"), &folder.path().join("data").join("link")).expect("a link can be made");

    // Act
    let entries = FoundEntry::all_at(&folder.path().join("data"), &AtomicBool::new(false)).expect("the folder can be read");

    // Assert
    assert_eq!(names(&folder, &entries), ["data", "data/b.txt", "data/deep", "data/deep/a.txt", "data/link"]);
}

/// Covers FILEOP-182 and FILEOP-183: nothing is found where nothing is, a write-protected file is known as one, and another text makes another entry.
#[test]
fn all_at_when_a_file_changes_should_find_another_entry() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    let path = folder.path().join("a.txt");
    let look = || FoundEntry::all_at(&path, &AtomicBool::new(false)).expect("the folder can be read");

    // Act
    let gone = look();
    fs::write(&path, "text").expect("the file can be written");
    let first = look();
    fs::write(&path, "another text").expect("the file can be written");
    let second = look();
    let mut permissions = fs::metadata(&path).expect("the file is there").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions.clone()).expect("the file can be protected");
    let protected = look();
    #[expect(clippy::permissions_set_readonly_false, reason = "the file of the test has to be removable again on every system")]
    permissions.set_readonly(false);
    fs::set_permissions(&path, permissions).expect("the file can be written again");

    // Assert
    assert!(gone.is_empty());
    assert!(first != second && first == first.clone());
    assert_eq!([first, second, protected].map(|entries| entries.iter().any(FoundEntry::is_write_protected)), [false, false, true]);
}
