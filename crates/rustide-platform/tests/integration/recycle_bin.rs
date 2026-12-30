//! Integration tests for [`RecycleBin`]: putting files and folders where the user can bring them back (FILEOP-052, FILEOP-053, FILEOP-056).
//!
//! No test puts anything into the bin of the person at the computer. They use a bin in a folder of their own, which has the layout of the freedesktop
//! specification (<https://specifications.freedesktop.org/trash/latest/>) on every system. What the bins of Windows and macOS do is a manual check.

use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use rustide_platform::{RecycleBin, RecycleBinError, fixtures::recycle_bin_in};
use rustide_testkit::link_folder;
use tempfile::TempDir;

/// The first line of every info file.
const HEADING: &str = "[Trash Info]";

/// A folder `Work` with things to delete, and a bin beside it.
struct Desk {
    /// The temporary folder.
    folder: TempDir,
}

impl Desk {
    /// Writes `Work/App/Shelf.cs`, `Work/App/Deep/Drawer.cs` and `Work/notes.txt`, each of which holds its own name.
    ///
    /// # Errors
    ///
    /// Returns why they could not be written.
    fn new() -> io::Result<Self> {
        let desk = Self { folder: tempfile::tempdir()? };
        for name in ["App/Shelf.cs", "App/Deep/Drawer.cs", "notes.txt"] {
            desk.write(name, name)?;
        }
        Ok(desk)
    }

    /// Writes `text` to the file `name` in `Work`, which is written with `/`, and returns its path.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn write(&self, name: &str, text: &str) -> io::Result<PathBuf> {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap_or(&path))?;
        fs::write(&path, text)?;
        Ok(path)
    }

    /// Returns the path of `name` in `Work`.
    fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.folder.path().join("Work"), |path, part| path.join(part))
    }

    /// Returns the folder of the bin, which need not be there.
    fn bin_folder(&self) -> PathBuf {
        self.folder.path().join("Trash")
    }

    /// Returns the bin, which takes items of any size.
    fn bin(&self) -> RecycleBin {
        recycle_bin_in(&self.bin_folder(), None)
    }

    /// Returns the paths of everything in `Work`, with the text of the files.
    fn everything(&self) -> BTreeSet<(PathBuf, Option<String>)> {
        everything_below(&self.path(""))
    }
}

/// Returns the paths of everything below `folder`, with the text of the files. Links are not followed.
fn everything_below(folder: &Path) -> BTreeSet<(PathBuf, Option<String>)> {
    let mut found = BTreeSet::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(next) = waiting.pop() {
        for path in fs::read_dir(next).into_iter().flatten().flatten().map(|entry| entry.path()) {
            if path.is_dir() && !path.is_symlink() {
                waiting.push(path.clone());
            }
            found.insert((path.clone(), fs::read_to_string(path).ok()));
        }
    }
    found
}

/// Returns the names in `folder`, or none when it cannot be read.
fn names_in(folder: &Path) -> BTreeSet<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
}

/// Returns the info file that belongs to the item at `taken` in the bin.
fn info_path(taken: &Path) -> Option<PathBuf> {
    let mut name = taken.file_name()?.to_os_string();
    name.push(".trashinfo");
    Some(taken.parent()?.parent()?.join("info").join(name))
}

/// Returns the value of `key` in the info file of the item at `taken`, when the file has the heading in its first line.
fn info(taken: &Path, key: &str) -> Option<String> {
    let text = fs::read_to_string(info_path(taken)?).ok()?;
    let mut lines = text.lines();
    if lines.next() != Some(HEADING) {
        return None;
    }
    lines.find_map(|line| line.strip_prefix(key)?.strip_prefix('=').map(str::to_owned))
}

/// Returns the path that `encoded` stands for, whose bytes can be written as `%` with two hexadecimal digits.
fn decoded(encoded: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = encoded.as_bytes();
    while let Some((first, others)) = rest.split_first() {
        if *first == b'%' {
            let digits = str::from_utf8(others.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
            rest = others.get(2..)?;
        } else {
            bytes.push(*first);
            rest = others;
        }
    }
    String::from_utf8(bytes).ok()
}

/// Returns whether `date` has the form `YYYY-MM-DDThh:mm:ss`.
fn is_date(date: &str) -> bool {
    let form = "0000-00-00T00:00:00";
    date.len() == form.len() && date.chars().zip(form.chars()).all(|(given, expected)| if expected == '0' { given.is_ascii_digit() } else { given == expected })
}

/// Covers FILEOP-052: the file is gone from its place and whole in the bin, which says where it was and when it was deleted.
#[test]
fn take_when_the_item_is_a_file_should_keep_it_with_its_place_and_date() {
    let mut names = vec!["App/Shelf.cs", "Shelf (not chosen).cs", "100% sure.txt", "M\u{f6}bel/\u{68da}.cs", ".hidden", "no ending", "a=b;c#d.txt"];
    if cfg!(unix) {
        names.extend(["two\nlines.txt", "back\\slash.txt", "quoted\".txt"]);
    }
    for name in names {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let path = desk.write(name, "the text").expect("the file can be written");
        let mut expected = desk.everything();
        expected.remove(&(path.clone(), Some("the text".to_owned())));

        // Act
        let taken = desk.bin().take(&path).unwrap_or_else(|error| panic!("{name}: {error}"));

        // Assert
        assert_eq!(desk.everything(), expected, "{name}");
        assert_eq!(taken.parent(), Some(desk.bin_folder().join("files").as_path()), "{name}");
        assert_eq!(taken.file_name(), path.file_name(), "{name}");
        assert_eq!(fs::read_to_string(&taken).ok().as_deref(), Some("the text"), "{name}");
        let place = info(&taken, "Path").unwrap_or_else(|| panic!("{name}: there is no info file"));
        assert!(place.is_ascii() && !place.contains(char::is_whitespace), "{name}: {place}");
        assert_eq!(decoded(&place).map(PathBuf::from), Some(path), "{name}: {place}");
        assert!(info(&taken, "DeletionDate").is_some_and(|date| is_date(&date)), "{name}");
    }
}

/// Covers FILEOP-052: a folder is one item, with everything in it.
#[test]
fn take_when_the_item_is_a_folder_should_keep_it_as_one() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    fs::create_dir_all(desk.path("App/Empty")).expect("the folder can be created");
    let path = desk.path("App");

    // Act
    let taken = desk.bin().take(&path).expect("the folder can be deleted");

    // Assert
    assert!(!path.exists());
    assert_eq!(names_in(&desk.bin_folder().join("files")), BTreeSet::from(["App".to_owned()]));
    assert_eq!(names_in(&desk.bin_folder().join("info")), BTreeSet::from(["App.trashinfo".to_owned()]));
    assert_eq!(names_in(&taken), ["Deep", "Empty", "Shelf.cs"].map(str::to_owned).into());
    assert_eq!(fs::read_to_string(taken.join("Deep").join("Drawer.cs")).ok().as_deref(), Some("App/Deep/Drawer.cs"));
}

/// Covers FILEOP-056: a link goes to the bin as the link that it is. What it leads to stays.
#[test]
fn take_when_the_item_is_a_link_should_leave_what_it_leads_to() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let link = desk.path("linked");
    link_folder(&desk.path("App"), &link).expect("a link can be made");

    // Act
    let taken = desk.bin().take(&link).expect("the link can be deleted");

    // Assert
    assert!(!link.is_symlink() && !link.exists());
    assert!(taken.is_symlink(), "{}", taken.display());
    assert_eq!(names_in(&desk.path("App")), ["Deep", "Shelf.cs"].map(str::to_owned).into());
}

/// Covers FILEOP-052: what is in the bin already is never replaced, also when only half of an earlier item is left. The name stays one that a person
/// recognizes, with its ending.
#[test]
fn take_when_the_name_is_taken_should_keep_both() {
    for occupied in ["an earlier item", "a file without its info", "an info without its file"] {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let bin = desk.bin();
        let bin_folder = desk.bin_folder();
        let earlier = match occupied {
            "an earlier item" => bin.take(&desk.path("App/Shelf.cs")).map_err(|error| error.to_string()),
            "a file without its info" => write_in(&bin_folder, "files", "Shelf.cs").map_err(|error| error.to_string()),
            _ => write_in(&bin_folder, "info", "Shelf.cs.trashinfo").map_err(|error| error.to_string()),
        };
        earlier.unwrap_or_else(|error| panic!("{occupied}: {error}"));
        let before = everything_below(&bin_folder);

        // Act
        let taken = ["the second", "the third"].map(|text| {
            let path = desk.write("App/Shelf.cs", text).expect("the file can be written");
            bin.take(&path).unwrap_or_else(|error| panic!("{occupied}: {error}"))
        });

        // Assert
        assert!(before.is_subset(&everything_below(&bin_folder)), "{occupied}: something was replaced");
        for (path, text) in taken.iter().zip(["the second", "the third"]) {
            assert_eq!(fs::read_to_string(path).ok().as_deref(), Some(text), "{occupied}");
            let name = path.file_name().map_or_default(|known| known.to_string_lossy().into_owned());
            assert!(name.starts_with("Shelf") && path.extension() == Some(OsStr::new("cs")) && name != "Shelf.cs", "{occupied}: {name}");
            assert_eq!(info(path, "Path").as_deref().and_then(decoded).map(PathBuf::from), Some(desk.path("App/Shelf.cs")), "{occupied}: {name}");
        }
    }
}

/// Writes a file `name` into the folder `part` of the bin in `bin_folder`, and returns its path.
///
/// # Errors
///
/// Returns why that did not work.
fn write_in(bin_folder: &Path, part: &str, name: &str) -> io::Result<PathBuf> {
    let folder = bin_folder.join(part);
    fs::create_dir_all(&folder)?;
    fs::write(folder.join(name), "from before")?;
    Ok(folder.join(name))
}

/// Covers FILEOP-053: what the bin would not keep is refused before anything happens, a folder by all that is in it. So nothing is ever deleted for good.
#[test]
fn take_when_the_item_is_too_large_should_refuse_it_and_change_nothing() {
    for (name, largest_item, is_taken) in
        [("notes.txt", 9, true), ("notes.txt", 8, false), ("App", 1_000, true), ("App", 25, false), ("App/Deep", 17, false), ("App/Deep", 1_000, true)]
    {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let bin = recycle_bin_in(&desk.bin_folder(), Some(largest_item));
        let before = desk.everything();

        // Act
        let taken = bin.take(&desk.path(name));

        // Assert
        if is_taken {
            assert!(taken.is_ok() && !desk.path(name).exists(), "{name}, {largest_item}: {taken:?}");
        } else {
            assert!(matches!(taken, Err(RecycleBinError::TooLarge)), "{name}, {largest_item}: {taken:?}");
            assert_eq!(desk.everything(), before, "{name}, {largest_item}");
            let left = [names_in(&desk.bin_folder().join("files")), names_in(&desk.bin_folder().join("info"))];
            assert_eq!(left, [BTreeSet::new(), BTreeSet::new()], "{name}, {largest_item}");
        }
    }
}

/// Covers FILEOP-052: where no bin can be there is none, which can be asked before, and nothing is deleted.
#[test]
fn take_when_there_is_no_bin_should_say_so_and_change_nothing() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    fs::write(desk.bin_folder(), "a file in the place of the bin").expect("the file can be written");
    let before = desk.everything();

    for name in ["notes.txt", "App"] {
        // Act
        let serves = desk.bin().serves(&desk.path(name)).map_err(|error| error.kind());
        let taken = desk.bin().take(&desk.path(name));

        // Assert
        assert_eq!(serves, Ok(false), "{name}");
        assert!(matches!(taken, Err(RecycleBinError::Missing)), "{name}: {taken:?}");
        assert_eq!(desk.everything(), before, "{name}");
    }
    assert_eq!(fs::read_to_string(desk.bin_folder()).ok().as_deref(), Some("a file in the place of the bin"));
}

/// Covers FILEOP-052: asking whether there is a bin makes none.
#[test]
fn serves_when_the_bin_was_never_used_should_say_yes_and_create_nothing() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let before = desk.everything();

    for name in ["notes.txt", "App"] {
        // Act
        let serves = desk.bin().serves(&desk.path(name)).map_err(|error| error.kind());

        // Assert
        assert_eq!(serves, Ok(true), "{name}");
    }
    assert!(!desk.bin_folder().exists());
    assert_eq!(desk.everything(), before);
}

/// Covers FILEOP-053 for an item that is not there, with the bin of the system as well: nothing can get into it by that.
#[test]
fn take_when_the_item_is_not_there_should_fail() {
    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let missing = desk.path("App/Missing.cs");

    for bin in [desk.bin(), RecycleBin::of_the_system()] {
        // Act
        let serves = bin.serves(&missing);
        let taken = bin.take(&missing);

        // Assert
        assert!(serves.as_ref().is_err_and(|error| error.kind() == io::ErrorKind::NotFound), "{bin:?}: {serves:?}");
        assert!(matches!(&taken, Err(RecycleBinError::Failed(error)) if error.kind() == io::ErrorKind::NotFound), "{bin:?}: {taken:?}");
    }
    assert_eq!(names_in(&desk.bin_folder().join("info")), BTreeSet::new(), "an info file is left");
}

/// Covers FILEOP-053: an item that cannot be moved, because another program uses it, stays whole, also when it is in the folder that is deleted.
#[cfg(windows)]
#[test]
fn take_when_a_file_is_in_use_should_leave_everything_where_it_was() {
    use std::os::windows::fs::OpenOptionsExt as _;

    for name in ["App/Deep/Drawer.cs", "App"] {
        // Arrange
        let desk = Desk::new().expect("the files can be written");
        let in_use = fs::File::options().read(true).share_mode(1).open(desk.path("App/Deep/Drawer.cs")).expect("the file can be opened");
        let before = desk.everything();

        // Act
        let taken = desk.bin().take(&desk.path(name));

        // Assert
        assert!(matches!(taken, Err(RecycleBinError::Failed(_))), "{name}: {taken:?}");
        assert_eq!(desk.everything(), before, "{name}");
        let left = [names_in(&desk.bin_folder().join("files")), names_in(&desk.bin_folder().join("info"))];
        assert_eq!(left, [BTreeSet::new(), BTreeSet::new()], "{name}");
        drop(in_use);
    }
}

/// Covers FILEOP-053: without the right to take an item out of its folder it stays whole, and no info file is left.
#[cfg(unix)]
#[test]
fn take_when_the_folder_cannot_be_changed_should_leave_everything_where_it_was() {
    use std::os::unix::fs::PermissionsExt as _;

    // Arrange
    let desk = Desk::new().expect("the files can be written");
    let before = desk.everything();
    fs::set_permissions(desk.path("App"), fs::Permissions::from_mode(0o555)).expect("the folder can be protected");
    // Who is root may change it all the same, so nothing can be tested then.
    let is_protected = fs::write(desk.path("App/new.txt"), "").is_err();

    // Act
    let taken = desk.bin().take(&desk.path("App/Shelf.cs"));

    // Assert
    fs::set_permissions(desk.path("App"), fs::Permissions::from_mode(0o755)).expect("the protection can be taken away");
    if is_protected {
        assert!(matches!(taken, Err(RecycleBinError::Failed(_))), "{taken:?}");
        assert_eq!(desk.everything(), before);
        let left = [names_in(&desk.bin_folder().join("files")), names_in(&desk.bin_folder().join("info"))];
        assert_eq!(left, [BTreeSet::new(), BTreeSet::new()]);
    }
}

/// Covers FILEOP-052: the texts call it what the system does.
#[test]
fn name_when_called_should_be_that_of_the_system() {
    // Act
    let name = RecycleBin::name();

    // Assert
    let expected = if cfg!(windows) {
        "recycle bin"
    } else if cfg!(target_os = "macos") {
        "Trash"
    } else {
        "trash"
    };
    assert_eq!(name, expected);
}

/// The trash folders that other drives have, as the freedesktop specification describes them.
#[cfg(target_os = "linux")]
mod on_other_drives {
    use std::{
        fs, io,
        os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink},
        path::{Path, PathBuf},
    };

    use rustide_platform::{RecycleBinError, fixtures::recycle_bin_on_drives};
    use tempfile::TempDir;

    use super::{decoded, info, names_in};

    /// Returns a temporary folder with the drive `Stick` in it, which holds the file `App/Shelf.cs`, the drive's top folder, and the number of the user.
    ///
    /// # Errors
    ///
    /// Returns why they could not be made.
    fn drive() -> io::Result<(TempDir, PathBuf, u32)> {
        let folder = tempfile::tempdir()?;
        let top = folder.path().join("Stick");
        fs::create_dir_all(top.join("App"))?;
        fs::write(top.join("App").join("Shelf.cs"), "the text")?;
        let user = fs::metadata(&top)?.uid();
        Ok((folder, top, user))
    }

    /// Returns whether only the user can look into the folder at `path`.
    fn is_private(path: &Path) -> bool {
        fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o077 == 0)
    }

    /// Makes the folder `.Trash` in `top`, which all users share.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn share_trash(top: &Path, mode: u32) -> io::Result<()> {
        fs::create_dir_all(top.join(".Trash"))?;
        fs::set_permissions(top.join(".Trash"), fs::Permissions::from_mode(mode))
    }

    /// Covers FILEOP-052: an item stays on its drive. It goes to the folder that all users share if that is safe, and else to the user's own.
    #[test]
    fn take_when_the_item_is_on_another_drive_should_keep_it_there() {
        for shared in ["none", "safe", "not marked", "a link"] {
            // Arrange
            let (folder, top, user) = drive().expect("the files can be written");
            let home = folder.path().join("Trash");
            let elsewhere = folder.path().join("Elsewhere");
            fs::create_dir_all(&elsewhere).expect("the folder can be created");
            match shared {
                "safe" => share_trash(&top, 0o1777),
                "not marked" => share_trash(&top, 0o777),
                "a link" => symlink(&elsewhere, top.join(".Trash")),
                _ => Ok(()),
            }
            .unwrap_or_else(|error| panic!("{shared}: {error}"));
            let expected = if shared == "safe" { top.join(".Trash").join(user.to_string()) } else { top.join(format!(".Trash-{user}")) };
            let path = top.join("App").join("Shelf.cs");

            // Act
            let taken = recycle_bin_on_drives(&home, &[&top]).take(&path).unwrap_or_else(|error| panic!("{shared}: {error}"));

            // Assert
            assert!(!path.exists() && !home.exists(), "{shared}");
            assert_eq!(taken, expected.join("files").join("Shelf.cs"), "{shared}");
            assert_eq!(fs::read_to_string(&taken).ok().as_deref(), Some("the text"), "{shared}");
            assert_eq!(info(&taken, "Path").as_deref().and_then(decoded).as_deref(), Some("App/Shelf.cs"), "{shared}: the place is relative to the drive");
            assert!(is_private(&expected), "{shared}: others can look into it");
            assert!(names_in(&elsewhere).is_empty(), "{shared}");
        }
    }

    /// Covers FILEOP-052: what is on no other drive goes to the folder in the user's home, which only the user can look into.
    #[test]
    fn take_when_the_item_is_on_the_drive_of_the_home_folder_should_use_that_one() {
        // Arrange
        let (folder, top, _user) = drive().expect("the files can be written");
        let home = folder.path().join("share").join("Trash");
        let path = folder.path().join("notes.txt");
        fs::write(&path, "the text").expect("the file can be written");

        // Act
        let taken = recycle_bin_on_drives(&home, &[&top]).take(&path).expect("the file can be deleted");

        // Assert
        assert_eq!(taken, home.join("files").join("notes.txt"));
        assert_eq!(info(&taken, "Path").as_deref().and_then(decoded).map(PathBuf::from), Some(path));
        assert!(is_private(&home));
        assert_eq!(names_in(&top), ["App".to_owned()].into());
    }

    /// Covers FILEOP-052 and FILEOP-053: a drive on which no such folder can be made has no trash. The item is not copied to another drive, and stays.
    #[test]
    fn take_when_the_drive_can_have_no_trash_should_say_so_and_change_nothing() {
        // Arrange
        let (folder, top, user) = drive().expect("the files can be written");
        let home = folder.path().join("Trash");
        fs::write(top.join(format!(".Trash-{user}")), "a file").expect("the file can be written");
        let path = top.join("App").join("Shelf.cs");
        let bin = recycle_bin_on_drives(&home, &[&top]);

        // Act
        let serves = bin.serves(&path).map_err(|error| error.kind());
        let taken = bin.take(&path);

        // Assert
        assert_eq!(serves, Ok(false));
        assert!(matches!(taken, Err(RecycleBinError::Missing)), "{taken:?}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("the text"));
        assert!(!home.exists());
    }
}

/// Covers FILEOP-050 and FILEOP-056: what somebody has agreed to lose for good is gone, a folder with everything in it, and of a link only the link.
#[test]
fn delete_for_good_when_an_item_is_there_should_leave_nothing_of_it_but_what_a_link_leads_to() {
    // Arrange
    let desk = Desk::new().expect("the files can be made");
    link_folder(&desk.path("App/Deep"), &desk.path("link")).expect("a link can be made");
    let bin = desk.bin();

    // Act
    bin.delete_for_good(&desk.path("link")).expect("the link can be deleted");
    let after_link = names_in(&desk.path("App/Deep"));
    bin.delete_for_good(&desk.path("App")).expect("the folder can be deleted");
    bin.delete_for_good(&desk.path("notes.txt")).expect("the file can be deleted");
    let missing = bin.delete_for_good(&desk.path("notes.txt")).map_err(|error| error.kind());

    // Assert
    assert_eq!(after_link, BTreeSet::from(["Drawer.cs".to_owned()]));
    assert_eq!((names_in(&desk.path("")).len(), names_in(&desk.bin_folder()).len(), missing), (0, 0, Err(io::ErrorKind::NotFound)));
}

/// Covers FILEOP-053: a program that must leave every file alone serves, takes and deletes nothing.
#[test]
fn that_takes_nothing_when_asked_should_delete_nothing() {
    // Arrange
    let desk = Desk::new().expect("the files can be made");
    let before = desk.everything();
    let bin = RecycleBin::that_takes_nothing();

    // Act
    let outcomes = ["notes.txt", "App"]
        .map(|name| desk.path(name))
        .map(|item| (bin.serves(&item).ok(), matches!(bin.take(&item), Err(RecycleBinError::Missing)), bin.delete_for_good(&item).is_err()));

    // Assert
    assert_eq!((outcomes, desk.everything()), ([(Some(false), true, true); 2], before));
}
