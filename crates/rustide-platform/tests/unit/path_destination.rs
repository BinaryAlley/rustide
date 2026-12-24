//! Unit tests for [`PathDestination`].

use std::{
    fs, io,
    path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf},
};

use proptest::{collection, prelude::*, sample::select};
use rustide_testkit::link_folder;
use tempfile::TempDir;

use crate::path_destination::{PathDestination, joined, normalize_lexically};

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

#[test]
fn normalize_lexically_when_path_has_dot_and_parent_segments_should_remove_them() {
    // Arrange
    let cases = [
        ("current folder", Path::new("/solution/./source"), Path::new("/solution/source")),
        ("parent folder", Path::new("/solution/source/../tests"), Path::new("/solution/tests")),
        ("parent of the root", Path::new("/../solution"), Path::new("/solution")),
        ("nothing to remove", Path::new("/solution/source"), Path::new("/solution/source")),
    ];

    for (case, path, expected) in cases {
        // Act
        let normalized = normalize_lexically(path);

        // Assert
        assert_eq!(normalized, expected, "case: {case}");
    }
}

/// Covers TESTEXP-027: a name that reads like a path of its own stays below what stands before it. Only Windows has such names.
#[test]
#[cfg(windows)]
fn normalize_lexically_when_a_name_reads_like_a_path_should_keep_what_stands_before_it() {
    let cases = [
        (r"\\?\C:\Shop\.\//server.invalid/share/Cart.cs", r"\\?\C:\Shop\//server.invalid/share/Cart.cs"),
        (r"\\?\C:\//./pipe/none", r"\\?\C:\//./pipe/none"),
        (r"\\?\C:\Shop\/other/Cart.cs", r"\\?\C:\Shop\/other/Cart.cs"),
        (r"\\?\C:\Shop\//server.invalid/share\..\Cart.cs", r"\\?\C:\Shop\Cart.cs"),
        (r"C:\Shop\D:\Cart.cs", r"C:\Shop\D:\Cart.cs"),
        (r"C:\D:\E:\Cart.cs", r"C:\D:\E:\Cart.cs"),
        (r"\\?\C:\Shop/\D:\Cart.cs", r"\\?\C:\Shop/\D:\Cart.cs"),
        (r"C:\Shop\Cart.cs:hidden", r"C:\Shop\Cart.cs:hidden"),
    ];

    for (path, expected) in cases {
        // Act
        let normalized = normalize_lexically(Path::new(path));

        // Assert
        assert_eq!(normalized.as_os_str(), expected, "case: {path}");
    }
}

/// Covers TESTEXP-027: following a path does not leave it for what a name below a missing folder reads like. Only Windows has such names.
#[test]
#[cfg(windows)]
fn of_when_a_name_below_a_missing_folder_reads_like_a_path_should_stay_below_that_folder() {
    // Arrange
    let folder = r"\\?\C:\rustide-no-such-folder";

    // Act
    let destination = PathDestination::of(Path::new(&format!(r"{folder}\/rustide-no-such-place/Cart.cs")));

    // Assert
    assert!(destination.lies_in(Path::new(folder)), "{destination:?}");
}

/// Covers TESTEXP-027: a name that reads like a path leads nowhere else below a link, and neither when `..` stands before or behind it. Only Windows has such
/// names.
#[test]
#[cfg(windows)]
fn of_when_a_name_below_a_link_reads_like_a_path_should_stay_where_the_link_leads() {
    // Arrange
    let (folder, stored) = folder_with_a_store().expect("a temporary folder can be filled");
    link_folder(&folder.path().join("store"), &folder.path().join("link")).expect("the folder can be linked");
    let rests = [
        r"link\/rustide-no-such-place/Cart.cs",
        r"link\missing\/rustide-no-such-place/Cart.cs",
        r"link\missing\..\/rustide-no-such-place/Cart.cs",
        r"link\missing\/rustide-no-such-place/more\..\Cart.cs",
        r"link\C:\Cart.cs",
        r"link\missing\C:\Cart.cs",
    ];

    for rest in rests {
        // Act
        let destination = PathDestination::of(Path::new(&format!(r"{}\{rest}", stored.display())));

        // Assert
        assert!(destination.path().is_none() || destination.lies_in(&stored.join("store")), "case: {rest}, {destination:?}");
    }
}

/// Covers TESTEXP-027: a name stays below the path it is added to, whatever that ends with. This fails: a share or a drive without a separator at its end, as a
/// link can name it, grows by the name, so `\\server.invalid\share` and `x:y` become another share. Only Windows has such paths.
#[test]
#[cfg(windows)]
fn push_part_when_the_path_is_a_bare_share_or_drive_should_keep_the_name_below_it() {
    use crate::path_destination::push_part;

    // Arrange
    let starts = [r"\\server.invalid\share", r"\\?\UNC\server.invalid\share", r"\\?\C:", r"C:\.", r"C:\", r"C:\Shop", r"C:\Shop\", r"\\server.invalid\share\"];
    let name = Path::new(r"\\?\C:\x:y").components().next_back().expect("the path has a name");

    // Act
    let grown = starts.map(|start| {
        let mut path = PathBuf::from(start);
        push_part(&mut path, name);
        (start, path)
    });

    // Assert
    let elsewhere: Vec<_> = grown.iter().filter(|(start, path)| !path.starts_with(start) || path.components().next_back() != Some(name)).collect();
    assert!(elsewhere.is_empty(), "these lead elsewhere: {elsewhere:?}");
}

/// Returns a strategy for the start of an ordinary path, in each form that the system has.
fn ordinary_start() -> impl Strategy<Value = &'static str> {
    let everywhere = ["", ".", "..", "/", "Shop", "Shop/", "../Shop", "/Shop", "/Shop/Tests/"];
    let on_windows = [
        "C:",
        "C:Shop",
        r"C:\",
        r"C:\Shop",
        r"C:\Shop\",
        r"\\?\C:\",
        r"\\?\C:\Shop",
        r"\\server.invalid\share",
        r"\\server.invalid\share\Shop",
        r"\\?\UNC\server.invalid\share",
        r"\\?\UNC\server.invalid\share\Shop",
    ];
    select(if cfg!(windows) { [everywhere.as_slice(), on_windows.as_slice()].concat() } else { everywhere.to_vec() })
}

proptest! {
    /// Covers TESTEXP-027: for an ordinary path, going on part by part leads to where the system's own way of joining paths does.
    #[test]
    fn joined_when_the_path_is_ordinary_should_be_what_joining_gives(
        start in ordinary_start(),
        parts in collection::vec(select(vec!["a", "B c", "\u{e9}.cs", ".git", "...", ".", ".."]), 1..=8),
        separator in select(vec!["/", "//"]),
    ) {
        // Arrange
        let rest = PathBuf::from(parts.join(separator));

        // Act
        let path = joined(Path::new(start), &rest.components());

        // Assert
        prop_assert_eq!(path, Path::new(start).join(&rest));
    }

    /// Covers TESTEXP-027: an ordinary path is normalized as it is when each part is pushed on those before it.
    #[test]
    fn normalize_lexically_when_the_path_is_ordinary_should_be_what_pushing_its_parts_gives(
        start in ordinary_start(),
        parts in collection::vec(select(vec!["a", "B c", "\u{e9}.cs", ".git", "...", ".", ".."]), 0..=8),
    ) {
        // Arrange
        let path = [&[start], parts.as_slice()].concat().join(MAIN_SEPARATOR_STR);
        let mut pushed = PathBuf::new();
        for component in Path::new(&path).components() {
            match component {
                Component::Prefix(_) | Component::RootDir | Component::Normal(_) => pushed.push(component),
                Component::CurDir => {}
                Component::ParentDir => drop(pushed.pop()),
            }
        }

        // Act
        let normalized = normalize_lexically(Path::new(&path));

        // Assert
        prop_assert_eq!(normalized.as_os_str(), pushed.as_os_str());
    }
}
