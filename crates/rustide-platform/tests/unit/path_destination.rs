//! Unit tests for [`PathDestination`].

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use tempfile::TempDir;

use crate::path_destination::PathDestination;

/// Makes `link` lead to `folder`, which need not exist. Windows needs no special right for a junction, as it does for other links.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(windows)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::process::{Command, Stdio};

    let status = Command::new("cmd").args(["/c", "mklink", "/J"]).args([link, folder]).stdout(Stdio::null()).status()?;
    if status.success() { Ok(()) } else { Err(io::Error::other("mklink did not work")) }
}

/// Makes `link` lead to `folder`, which need not exist.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(unix)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::os::unix::fs::symlink;

    symlink(folder, link)
}

/// Returns a new folder that holds the folder `store`, and the path the disk has for it.
///
/// # Errors
///
/// Returns why it could not be made.
fn folder_with_a_store() -> io::Result<(TempDir, PathBuf)> {
    let folder = TempDir::new()?;
    fs::create_dir_all(folder.path().join("store"))?;
    let stored = fs::canonicalize(folder.path())?;
    Ok((folder, stored))
}

#[test]
fn of_when_links_are_on_the_way_should_lead_to_where_the_last_one_does() {
    // Arrange
    let (folder, stored) = folder_with_a_store().expect("a temporary folder can be filled");
    link_folder(&folder.path().join("store"), &folder.path().join("first")).expect("the folder can be linked");
    link_folder(&folder.path().join("first"), &folder.path().join("second")).expect("the folder can be linked");

    // Act
    let destination = PathDestination::of(&folder.path().join("second").join("not-there-yet.txt"));

    // Assert
    assert_eq!(destination.path(), Some(stored.join("store").join("not-there-yet.txt").as_path()));
    assert!(!destination.is_in_git_folder());
}

/// A path that is written as the disk has it needs no walk, and every other one, however little it differs, still gets one.
#[test]
fn of_when_the_path_exists_should_lead_to_the_same_place_however_it_is_written() {
    // Arrange
    let (folder, stored) = folder_with_a_store().expect("a temporary folder can be filled");
    let file = stored.join("store").join(".git").join("config");
    fs::create_dir_all(stored.join("store").join(".git")).expect("the folder can be created");
    fs::write(&file, "").expect("the file can be written");
    link_folder(&folder.path().join("store").join(".git"), &folder.path().join("link")).expect("the folder can be linked");
    let as_stored = PathDestination::of(&file);

    for rest in ["store/.git/config", "store/../store/.git/config", "link/config"] {
        // Act
        let destination = PathDestination::of(&folder.path().join(rest));

        // Assert
        assert_eq!(destination, as_stored, "case: {rest}");
    }
    assert_eq!(as_stored.path(), Some(file.as_path()));
    assert!(as_stored.is_in_git_folder());
}

/// Covers GITBASE-098, "Under another name": the folder behind the link is known as well as that it is Git's.
#[test]
fn of_when_a_link_is_named_like_gits_folder_should_say_so_and_still_lead_on() {
    // Arrange
    let (folder, stored) = folder_with_a_store().expect("a temporary folder can be filled");
    link_folder(&folder.path().join("store"), &folder.path().join(".git")).expect("the folder can be linked");

    // Act
    let through_the_link = PathDestination::of(&folder.path().join(".git").join("config"));
    let directly = PathDestination::of(&folder.path().join("store").join("config"));

    // Assert
    assert_eq!(through_the_link.path(), Some(stored.join("store").join("config").as_path()));
    assert!(through_the_link.is_in_git_folder());
    assert_eq!(directly.path(), through_the_link.path());
    assert!(!directly.is_in_git_folder(), "its own name says nothing");
}

#[test]
fn of_when_links_lead_to_each_other_should_lead_nowhere() {
    for (name, is_in_git_folder) in [("first", false), (".git", true)] {
        // Arrange
        let folder = TempDir::new().expect("a temporary folder can be created");
        link_folder(&folder.path().join("second"), &folder.path().join(name)).expect("the folder can be linked");
        link_folder(&folder.path().join(name), &folder.path().join("second")).expect("the folder can be linked");

        // Act
        let destination = PathDestination::of(&folder.path().join(name).join("config"));

        // Assert
        assert_eq!(destination.path(), None, "case: {name}");
        assert_eq!(destination.is_in_git_folder(), is_in_git_folder, "case: {name}");
        assert!(!destination.lies_in(folder.path()), "case: {name}");
    }
}

#[test]
fn by_name_when_a_link_is_on_the_way_should_not_notice_it() {
    // Arrange
    let (folder, _) = folder_with_a_store().expect("a temporary folder can be filled");
    link_folder(&folder.path().join("store"), &folder.path().join("link")).expect("the folder can be linked");
    let path = folder.path().join("link").join("config");

    // Act
    let destination = PathDestination::by_name(&path);

    // Assert
    assert_eq!(destination.path(), Some(path.as_path()));
}

/// Covers GITBASE-098 for what can be seen without the disk.
#[test]
fn by_name_when_names_look_like_gits_folder_should_tell_which_are() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let cases = [
        (".git", true),
        (".GIT/config", true),
        ("library/.git/hooks/new", true),
        ("missing/../.git/config", true),
        (".git::$INDEX_ALLOCATION/config", true),
        (".git/../notes.txt", false),
        (".gitignore", false),
        ("my.git/config", false),
        ("git/config", false),
    ];

    for (rest, expected) in cases {
        // Act
        let destination = PathDestination::by_name(Path::new(&format!("{}/{rest}", folder.path().display())));

        // Assert
        assert_eq!(destination.is_in_git_folder(), expected, "case: {rest}");
    }
}

#[test]
fn by_name_when_there_is_no_path_should_lead_nowhere() {
    // Act
    let destination = PathDestination::by_name(Path::new(""));

    // Assert
    assert_eq!(destination.path(), None);
    assert!(!destination.is_in_git_folder());
}

#[test]
fn lies_in_when_folders_are_compared_should_count_the_folder_itself_and_all_below_it() {
    // Arrange
    let (folder, stored) = folder_with_a_store().expect("a temporary folder can be filled");
    let store = folder.path().join("store");
    let does_case_count = !cfg!(any(windows, target_os = "macos"));
    let cases = [
        ("store", true),
        ("store/hooks/new", true),
        ("store/../store/config", true),
        ("stores/config", false),
        ("store/../notes.txt", false),
        ("STORE/config", !does_case_count),
    ];

    for (rest, expected) in cases {
        // Act
        let destination = PathDestination::by_name(Path::new(&format!("{}/{rest}", folder.path().display())));

        // Assert
        assert_eq!(destination.lies_in(&store), expected, "case: {rest}");
    }
    assert!(!PathDestination::by_name(folder.path()).lies_in(&store), "the folder above");
    assert!(PathDestination::by_name(&stored.join("store")).lies_in(&stored), "the path as the disk has it");
}

/// Windows writes the same drive and the same share in two ways, and the disk answers with the longer one.
#[test]
#[cfg(windows)]
fn lies_in_when_windows_writes_the_start_in_another_way_should_not_make_a_difference() {
    for (path, folder, expected) in [
        (r"C:\store\config", r"\\?\C:\store", true),
        (r"\\?\c:\store\config", r"C:\store", true),
        (r"\\server\share\store\config", r"\\?\UNC\server\share\store", true),
        (r"\\other\share\store\config", r"\\?\UNC\server\share\store", false),
        (r"D:\store\config", r"\\?\C:\store", false),
        (r"\\.\pipe\store", r"C:\store", false),
    ] {
        // Act
        let lies_in = PathDestination::by_name(Path::new(path)).lies_in(Path::new(folder));

        // Assert
        assert_eq!(lies_in, expected, "case: {path} in {folder}");
    }
}
