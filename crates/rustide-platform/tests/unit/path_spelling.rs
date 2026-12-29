//! Unit tests for the spellings of paths.

use std::{
    ffi::OsString,
    fs, io,
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
};

use proptest::{collection, prelude::*, sample::select};
use tempfile::TempDir;

use crate::{
    is_same_path, normalize_lexically, path_after_rename,
    path_spelling::{go_up_as_linux_does, plain_by_text},
    plain_path, plain_path_on_disk, small_letter, with_own_separators,
};

/// The root the paths of the tests start at.
const ROOT: &str = if cfg!(windows) { r"C:\" } else { "/" };

/// Makes `link` lead to `folder`. Windows needs no special right for a junction, as it does for other links.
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

/// Makes `link` lead to `folder`.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(unix)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::os::unix::fs::symlink;

    symlink(folder, link)
}

/// Returns the path below [`ROOT`] whose parts `parts` lists, with `separator` between them.
fn below_root(parts: &[&str], separator: &str) -> PathBuf {
    PathBuf::from(format!("{ROOT}{}", parts.join(separator)))
}

#[test]
fn plain_by_text_when_dots_and_separators_say_nothing_should_leave_them_out() {
    // Arrange
    let cases = [
        ("plain already", format!("{ROOT}work{MAIN_SEPARATOR_STR}notes.txt")),
        ("a dot", format!("{ROOT}./work/./notes.txt")),
        ("two separators", format!("{ROOT}work//notes.txt")),
        ("above the root", format!("{ROOT}../work/notes.txt")),
    ];

    for (case, written) in cases {
        for follows_links in [true, false] {
            // Act
            let plain = plain_by_text(Path::new(&written), follows_links).map(PathBuf::into_os_string);

            // Assert
            assert_eq!(plain, Some(OsString::from(format!("{ROOT}work{MAIN_SEPARATOR_STR}notes.txt"))), "case: {case}, links: {follows_links}");
        }
    }
}

#[test]
fn plain_by_text_when_a_name_comes_before_the_parent_folder_should_know_only_where_links_do_not_count() {
    // Arrange
    let path = below_root(&["work", "..", "shared", "notes.txt"], "/");

    // Act
    let followed = plain_by_text(&path, true);

    // Assert
    assert_eq!(followed, None, "work can be a link");
    if cfg!(windows) {
        assert_eq!(plain_path(&path), Some(below_root(&["shared", "notes.txt"], "/")));
    } else {
        assert_eq!(plain_path(&path), None);
    }
}

#[test]
fn plain_path_when_the_path_is_relative_or_plain_should_leave_it_as_it_is_written() {
    let mixed_separators = format!("{ROOT}work/notes.txt");
    for written in ["", "notes.txt", "../notes.txt", "work/../notes.txt", &mixed_separators] {
        // Act
        let plain = plain_path(Path::new(written)).map(PathBuf::into_os_string);

        // Assert
        assert_eq!(plain, Some(OsString::from(written)), "case: {written:?}");
    }
}

#[test]
fn with_own_separators_when_called_should_change_only_what_stands_between_the_names() {
    // Arrange
    let cases = [
        ("plain", below_root(&["work", "notes.txt"], MAIN_SEPARATOR_STR), below_root(&["work", "notes.txt"], MAIN_SEPARATOR_STR)),
        ("the separator of Git", below_root(&["work", "notes.txt"], "/"), below_root(&["work", "notes.txt"], MAIN_SEPARATOR_STR)),
        ("two separators and a dot", below_root(&["work", ".", "notes.txt"], "//"), below_root(&["work", "notes.txt"], MAIN_SEPARATOR_STR)),
        // Where that leads can depend on links.
        ("the parent folder", below_root(&["work", "..", "notes.txt"], "/"), below_root(&["work", "..", "notes.txt"], MAIN_SEPARATOR_STR)),
        ("a relative path", PathBuf::from("work/notes.txt"), ["work", "notes.txt"].iter().collect()),
        ("nothing", PathBuf::new(), PathBuf::new()),
    ];

    for (case, path, expected) in cases {
        // Act
        let written = with_own_separators(&path);

        // Assert
        assert_eq!(written.as_os_str(), expected.as_os_str(), "case: {case}");
    }
}

#[test]
fn go_up_as_linux_does_when_the_parent_of_a_link_is_meant_should_go_above_the_folder_it_leads_to() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let stored = fs::canonicalize(folder.path()).expect("the folder exists");
    fs::create_dir_all(stored.join("far").join("store")).expect("the folder can be created");
    fs::create_dir_all(stored.join("near")).expect("the folder can be created");
    let link = stored.join("near").join("link");
    link_folder(&stored.join("far").join("store"), &link).expect("the folder can be linked");
    let cases = [
        ("behind the link", vec!["near", "link", "x"], stored.join("near").join("link").join("x")),
        ("above the link", vec!["near", "link", "..", "x"], stored.join("far").join("x")),
        ("above a folder", vec!["near", "..", "far", "x"], stored.join("far").join("x")),
        ("above a folder behind the link", vec!["near", "link", "inner", "..", "x"], link.join("x")),
        ("twice above the link", vec!["near", "link", "..", "..", "x"], stored.join("x")),
        ("above a folder that is missing", vec!["missing", "..", "x"], stored.join("x")),
    ];

    for (case, parts, expected) in cases {
        // Pushed on a path that Windows takes as it is, `..` would go at once.
        let written = parts.iter().fold(folder.path().as_os_str().to_owned(), |mut written, part| {
            written.push(MAIN_SEPARATOR_STR);
            written.push(part);
            written
        });

        // Act
        let reached = go_up_as_linux_does(Path::new(&written)).expect("every link leads somewhere");

        // Assert
        let common = |path: &Path| path.strip_prefix(folder.path()).or_else(|_| path.strip_prefix(&stored)).map(Path::to_path_buf);
        assert_eq!(common(&reached), common(&expected), "case: {case}");
        assert!(common(&expected).is_ok(), "case: {case}");
    }
}

#[test]
fn plain_path_on_disk_when_folders_are_no_links_should_return_the_plain_path() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    fs::create_dir_all(folder.path().join("work")).expect("the folder can be created");

    // Act
    let plain = plain_path_on_disk(&folder.path().join("work").join("..").join("notes.txt"));

    // Assert
    assert_eq!(plain, Some(folder.path().join("notes.txt")));
}

#[test]
fn is_same_path_when_paths_differ_should_say_whether_they_mean_the_same() {
    // Arrange
    let path = below_root(&["Work", "Notes.txt"], "/");
    let ignores_case = cfg!(any(windows, target_os = "macos"));
    let cases = [
        ("itself", path.clone(), true),
        ("other letters", below_root(&["WORK", "notes.TXT"], "/"), ignores_case),
        ("another name", below_root(&["Work", "Notes.text"], "/"), false),
        ("its folder", below_root(&["Work"], "/"), false),
        ("something in it", below_root(&["Work", "Notes.txt", "more"], "/"), false),
        ("a relative path", PathBuf::from("Work/Notes.txt"), false),
    ];

    for (case, other, expected) in cases {
        // Act
        let answers = (is_same_path(&path, &other), is_same_path(&other, &path));

        // Assert
        assert_eq!(answers, (expected, expected), "case: {case}");
    }
}

#[cfg(windows)]
#[test]
fn is_same_path_when_a_drive_or_share_is_written_in_both_ways_should_take_them_for_the_same() {
    // Arrange
    let cases = [
        (r"C:\work\notes.txt", r"\\?\C:\work\notes.txt", true),
        (r"C:\work\notes.txt", r"c:\work\notes.txt", true),
        (r"C:\work\notes.txt", r"D:\work\notes.txt", false),
        (r"\\server\share\notes.txt", r"\\?\UNC\SERVER\share\notes.txt", true),
    ];

    for (first, second, expected) in cases {
        // Act
        let is_same = is_same_path(Path::new(first), Path::new(second));

        // Assert
        assert_eq!(is_same, expected, "case: {first} and {second}");
    }
}

proptest! {
    #[test]
    fn plain_by_text_when_a_path_is_written_with_dots_should_mean_what_removing_them_leaves(
        parts in collection::vec(select(vec!["a", "B", "\u{e9}", ".", ".."]), 0..=12),
        separator in select(vec!["/", "//"]),
    ) {
        // Arrange
        let path = below_root(&parts, separator);

        // Act
        let plain = plain_by_text(&path, false).expect("the text is enough where links do not count");

        // Assert
        prop_assert!(is_same_path(&plain, &normalize_lexically(&path)), "{} is not {}", plain.display(), path.display());
        prop_assert_eq!(plain_by_text(&plain, true), Some(plain), "a plain path needs no disk");
    }
}

/// Letters that only share their small letter with another one are other letters on the disks that ignore capitals.
#[test]
fn small_letter_when_a_letter_has_no_pair_should_leave_it() {
    let cases =
        [('A', 'a'), ('a', 'a'), ('\u{c4}', '\u{e4}'), ('\u{1e9e}', '\u{1e9e}'), ('\u{df}', '\u{df}'), ('\u{212a}', '\u{212a}'), ('\u{130}', '\u{130}')];
    for (letter, expected) in cases {
        // Act
        let small = small_letter(letter);

        // Assert
        assert_eq!(small, expected, "{letter}");
    }
}

/// Covers FILEOP-078: what is at or below a renamed path has another one afterwards, and nothing else, also not what only begins with the same letters.
#[test]
fn path_after_rename_when_asked_should_move_only_what_is_at_or_below_the_old_path() {
    let (old, new) = (Path::new("/work/Models"), Path::new("/work/Entities"));
    let cases = [
        ("/work/Models", Some("/work/Entities")),
        ("/work/Models/Order.cs", Some("/work/Entities/Order.cs")),
        ("/work/Models/Deep/Order.cs", Some("/work/Entities/Deep/Order.cs")),
        ("/work/ModelsOld/Order.cs", None),
        ("/work", None),
        ("/other/Models", None),
    ];
    for (path, expected) in cases {
        // Act
        let renamed = path_after_rename(Path::new(path), old, new);

        // Assert
        assert_eq!(renamed, expected.map(PathBuf::from), "case: {path}");
    }
}
