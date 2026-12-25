//! Integration tests for [`DesktopEntry`]: the entry for the application menu and the icons that a desktop on Linux shows Rustide with (MAINWIN-050).
//!
//! No test writes into the data folder of the person at the computer: each has a home and a system folder of its own.

use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

use rustide_platform::{AccountKind, DesktopEntry, DesktopEntryChange, DesktopEntryError};
use tempfile::TempDir;

/// The entry, seen from the data folder.
const ENTRY: &str = "applications/rustide.desktop";

/// The sizes that the icon is there in.
const SIZES: [u16; 3] = [16, 48, 256];

/// A home, a system folder and unpacked Rustides beside each other.
struct Computer {
    /// The temporary folder.
    folder: TempDir,
}

impl Computer {
    /// Returns a computer with an empty home and Rustide unpacked in the folder `first`.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written.
    fn new() -> io::Result<Self> {
        let computer = Self { folder: tempfile::tempdir()? };
        fs::create_dir_all(computer.home())?;
        computer.unpack("first", "drawn first")?;
        Ok(computer)
    }

    /// Returns the user's home.
    fn home(&self) -> PathBuf {
        self.folder.path().join("home")
    }

    /// Returns the user's data folder, which need not be there.
    fn data(&self) -> PathBuf {
        self.home().join(".local").join("share")
    }

    /// Returns the data folder of the system, which need not be there.
    fn system(&self) -> PathBuf {
        self.folder.path().join("system")
    }

    /// Unpacks a Rustide into the folder `name`, whose icons hold `drawing`.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written.
    fn unpack(&self, name: &str, drawing: &str) -> io::Result<()> {
        let icons = self.folder.path().join(name).join("assets/icons/application");
        fs::create_dir_all(&icons)?;
        for size in SIZES {
            fs::write(icons.join(format!("rustide-{size}.png")), format!("{drawing} at {size}"))?;
        }
        fs::write(icons.join("rustide.ico"), "for Windows")?;
        fs::write(icons.join("rustide-large.png"), "of no size")?;
        fs::write(self.folder.path().join(name).join("rustide"), "the program")
    }

    /// Returns the environment variables of the user.
    fn variables(&self) -> BTreeMap<&'static str, OsString> {
        BTreeMap::from([("HOME", self.home().into_os_string()), ("XDG_DATA_DIRS", self.system().into_os_string())])
    }

    /// Returns the entry for the Rustide in the folder `name`, started with `variables` by an account of the kind `account`.
    fn entry_with(&self, name: &str, variables: &BTreeMap<&'static str, OsString>, account: AccountKind) -> Option<DesktopEntry> {
        let folder = self.folder.path().join(name);
        DesktopEntry::from_environment(|wanted| variables.get(wanted).cloned(), &folder.join("rustide"), &folder.join("assets"), account)
    }

    /// Returns the entry for the Rustide in the folder `name`.
    #[expect(clippy::expect_used, reason = "a home that is not found must fail the test that needs it")]
    fn entry(&self, name: &str) -> DesktopEntry {
        self.entry_with(name, &self.variables(), AccountKind::User).expect("the user has a home")
    }

    /// Writes `text` to the file `name` below `folder`.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn write(folder: &Path, name: &str, text: &str) -> io::Result<()> {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap_or(folder))?;
        fs::write(path, text)
    }
}

/// Returns every file below `folder` with its content, named with `/`, or nothing when the folder is not there.
fn files_in(folder: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for item in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if item.path().is_dir() {
            found.extend(files_in(&item.path()).into_iter().map(|(inner, text)| (format!("{name}/{inner}"), text)));
        } else {
            found.insert(name, fs::read_to_string(item.path()).unwrap_or_default());
        }
    }
    found
}

/// Returns the value of `key` in the entry `text`.
fn value_of<'text>(text: &'text str, key: &str) -> Option<&'text str> {
    text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
}

/// Returns the name of the icon of `size` pixels, seen from the data folder.
fn icon(size: u16) -> String {
    format!("icons/hicolor/{size}x{size}/apps/rustide.png")
}

/// Covers MAINWIN-050. What the test of the former script checked about the files holds here too.
#[test]
fn add_when_nothing_is_there_should_write_the_entry_and_every_icon_into_the_data_folder_of_the_user() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");

    // Act
    let added = computer.entry("first").add();

    // Assert
    assert!(matches!(added, Ok(DesktopEntryChange::Changed)), "{added:?}");
    let files = files_in(&computer.home());
    let expected: Vec<String> = [ENTRY.to_owned()].into_iter().chain(SIZES.map(icon)).map(|name| format!(".local/share/{name}")).collect();
    assert_eq!(files.len(), expected.len(), "{files:?}");
    assert!(expected.iter().all(|name| files.contains_key(name)), "{files:?}");
    for size in SIZES {
        assert_eq!(files.get(&format!(".local/share/{}", icon(size))), Some(&format!("drawn first at {size}")));
    }
    let text = files.get(&format!(".local/share/{ENTRY}")).expect("the entry is there");
    assert!(!text.contains('\r'), "{text}");
    assert_eq!(text.lines().find(|line| !line.starts_with('#')), Some("[Desktop Entry]"));
    for (key, value) in [("Type", "Application"), ("Name", "Rustide"), ("Icon", "rustide"), ("Terminal", "false"), ("StartupWMClass", "rustide")] {
        assert_eq!(value_of(text, key), Some(value), "{key}");
    }
    assert!(value_of(text, "Categories").is_some_and(|categories| categories.split(';').any(|category| category == "Development")), "{text}");
    assert!(value_of(text, "Exec").is_some_and(|program| program.starts_with('"') && program.ends_with("rustide\"")), "{text}");
}

/// Covers MAINWIN-050: when all is right, nothing is written, also when the user has changed something else in the entry.
#[test]
fn add_when_all_is_right_should_write_nothing() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    computer.entry("first").add().expect("the entry can be written");
    let path = computer.data().join(ENTRY);
    let changed = fs::read_to_string(&path).expect("the entry can be read").replace("Name=Rustide", "Name=My Rustide");
    fs::write(&path, changed).expect("the entry can be changed");
    let before = files_in(&computer.home());
    let written = fs::metadata(&path).and_then(|metadata| metadata.modified()).ok();

    // Act
    let added = computer.entry("first").add();

    // Assert
    assert!(matches!(added, Ok(DesktopEntryChange::Unchanged)), "{added:?}");
    assert_eq!(files_in(&computer.home()), before);
    assert_eq!(fs::metadata(&path).and_then(|metadata| metadata.modified()).ok(), written);
}

/// Covers MAINWIN-050: the folder was moved, or a newer Rustide has another icon.
#[test]
fn add_when_rustide_was_moved_or_has_another_icon_should_renew_what_is_not_right() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    computer.unpack("moved here", "drawn first").expect("the files can be written");
    computer.unpack("newer", "drawn anew").expect("the files can be written");
    computer.entry("first").add().expect("the entry can be written");

    for (name, drawing) in [("moved here", "drawn first"), ("newer", "drawn anew")] {
        // Act
        let added = computer.entry(name).add();

        // Assert
        assert!(matches!(added, Ok(DesktopEntryChange::Changed)), "{name}: {added:?}");
        let files = files_in(&computer.data());
        let program = files.get(ENTRY).and_then(|text| value_of(text, "Exec")).unwrap_or_default();
        assert!(program.contains(name), "{name}: {program}");
        for size in SIZES {
            assert_eq!(files.get(&icon(size)), Some(&format!("{drawing} at {size}")), "{name}");
        }
        let again = computer.entry(name).add();
        assert!(matches!(again, Ok(DesktopEntryChange::Unchanged)), "{name}: {again:?}");
    }
}

/// Covers MAINWIN-050: a size that a newer Rustide has no more does not stay behind.
#[test]
fn add_when_a_size_is_gone_should_delete_its_icon() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    computer.entry("first").add().expect("the entry can be written");
    fs::remove_file(computer.folder.path().join("first/assets/icons/application/rustide-16.png")).expect("the size can be left out");

    // Act
    let added = computer.entry("first").add();

    // Assert
    assert!(matches!(added, Ok(DesktopEntryChange::Changed)), "{added:?}");
    let files = files_in(&computer.data());
    assert!(!files.contains_key(&icon(16)) && files.contains_key(&icon(48)), "{files:?}");
}

/// Covers MAINWIN-050: a deleted icon comes back while the entry is still right.
#[test]
fn add_when_an_icon_is_missing_should_write_it_again() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    computer.entry("first").add().expect("the entry can be written");
    let before = files_in(&computer.data());
    fs::remove_file(computer.data().join(icon(48))).expect("the icon can be deleted");

    // Act
    let added = computer.entry("first").add();

    // Assert
    assert!(matches!(added, Ok(DesktopEntryChange::Changed)), "{added:?}");
    assert_eq!(files_in(&computer.data()), before);
}

/// Covers MAINWIN-050: an entry that Rustide did not write stays as it is, and nothing comes beside it.
#[test]
fn add_and_remove_when_the_entry_is_not_rustides_should_leave_everything_as_it_is() {
    let large = format!("[Desktop Entry]\nX-Rustide-Icons=\n{}", "#".repeat(2 << 20));
    for (case, text) in [("an entry of the user", "[Desktop Entry]\nName=Rustide\nExec=my-script\n"), ("empty", ""), ("too large for an entry", &large)] {
        // Arrange
        let computer = Computer::new().expect("the files can be written");
        Computer::write(&computer.data(), ENTRY, text).expect("the entry can be written");
        Computer::write(&computer.data(), &icon(48), "drawn by the user").expect("the icon can be written");
        let before = files_in(&computer.home());

        // Act
        let results = [computer.entry("first").add(), computer.entry("first").remove()];

        // Assert
        for result in results {
            assert!(matches!(result, Err(DesktopEntryError::NotRustides { .. })), "{case}: {result:?}");
        }
        assert_eq!(files_in(&computer.home()), before, "{case}");
    }
}

/// Covers MAINWIN-050: a folder in the place of the entry is not Rustide's either.
#[test]
fn add_when_a_folder_has_the_name_of_the_entry_should_leave_it() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    fs::create_dir_all(computer.data().join(ENTRY)).expect("the folder can be made");

    // Act
    let added = computer.entry("first").add();

    // Assert
    assert!(matches!(added, Err(DesktopEntryError::NotRustides { .. })), "{added:?}");
    assert!(files_in(&computer.home()).is_empty());
}

/// Covers MAINWIN-050: an icon that Rustide did not write stays, before, during and after.
#[test]
fn add_and_remove_when_one_icon_is_not_rustides_should_leave_that_one() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    Computer::write(&computer.data(), &icon(48), "drawn by the user").expect("the icon can be written");

    // Act
    let added = computer.entry("first").add();
    let after_adding = files_in(&computer.data());
    let again = computer.entry("first").add();
    let removed = computer.entry("first").remove();

    // Assert
    assert!(matches!(added, Ok(DesktopEntryChange::Changed)), "{added:?}");
    assert_eq!(after_adding.get(&icon(48)).map(String::as_str), Some("drawn by the user"));
    assert!(after_adding.contains_key(&icon(16)) && after_adding.contains_key(ENTRY), "{after_adding:?}");
    assert!(matches!(again, Ok(DesktopEntryChange::Unchanged)), "{again:?}");
    assert!(matches!(removed, Ok(DesktopEntryChange::Changed)), "{removed:?}");
    assert_eq!(files_in(&computer.data()), BTreeMap::from([(icon(48), "drawn by the user".to_owned())]));
}

/// Covers MAINWIN-050: an icon that the user has put in the place of Rustide's is the user's.
#[test]
fn add_when_the_user_has_replaced_an_icon_should_leave_it() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    computer.unpack("newer", "drawn anew").expect("the files can be written");
    computer.entry("first").add().expect("the entry can be written");
    Computer::write(&computer.data(), &icon(48), "drawn by the user").expect("the icon can be written");

    // Act
    let added = computer.entry("newer").add();

    // Assert
    assert!(matches!(added, Ok(DesktopEntryChange::Changed)), "{added:?}");
    let files = files_in(&computer.data());
    assert_eq!(files.get(&icon(48)).map(String::as_str), Some("drawn by the user"));
    assert_eq!(files.get(&icon(16)).map(String::as_str), Some("drawn anew at 16"));
}

/// Covers MAINWIN-050: never by root, and never when the system has an entry for Rustide.
#[test]
fn add_when_it_is_not_for_rustide_to_add_should_write_nothing() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    let superuser = computer.entry_with("first", &computer.variables(), AccountKind::Superuser).expect("root has a home");

    // Act
    let by_root = superuser.add();
    let removed_by_root = superuser.remove();
    Computer::write(&computer.system(), ENTRY, "[Desktop Entry]\n").expect("the system's entry can be written");
    let beside_the_system = computer.entry("first").add();

    // Assert
    assert!(matches!(by_root, Err(DesktopEntryError::Superuser)), "{by_root:?}");
    assert!(matches!(removed_by_root, Err(DesktopEntryError::Superuser)), "{removed_by_root:?}");
    assert!(matches!(beside_the_system, Err(DesktopEntryError::SystemHasOne { .. })), "{beside_the_system:?}");
    assert!(files_in(&computer.home()).is_empty());
}

/// Covers MAINWIN-050: some systems name the user's own data folder among those of the system. Rustide's entry there is not the system's.
#[test]
fn add_when_the_folders_of_the_system_name_that_of_the_user_should_go_on() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    let mut variables = computer.variables();
    variables.insert("XDG_DATA_DIRS", env::join_paths([computer.system(), computer.data()]).expect("the paths have no separator"));
    let entry = computer.entry_with("first", &variables, AccountKind::User).expect("the user has a home");
    entry.add().expect("the entry can be written");

    // Act
    let again = entry.add();

    // Assert
    assert!(matches!(again, Ok(DesktopEntryChange::Unchanged)), "{again:?}");
}

/// Covers MAINWIN-050: without the program or its icons there is nothing to show.
#[test]
fn add_when_the_program_or_its_icons_are_missing_should_write_nothing() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    computer.unpack("without program", "drawn").expect("the files can be written");
    computer.unpack("without icons", "drawn").expect("the files can be written");
    fs::remove_file(computer.folder.path().join("without program/rustide")).expect("the program can be deleted");
    fs::remove_dir_all(computer.folder.path().join("without icons/assets")).expect("the icons can be deleted");

    // Act
    let without_program = computer.entry("without program").add();
    let without_icons = computer.entry("without icons").add();

    // Assert
    assert!(matches!(without_program, Err(DesktopEntryError::UnusableProgram { .. })), "{without_program:?}");
    assert!(matches!(without_icons, Err(DesktopEntryError::NoIcons { .. })), "{without_icons:?}");
    assert!(files_in(&computer.home()).is_empty());
}

/// Covers MAINWIN-050: a desktop entry cannot start a program whose path has an equals sign.
#[test]
fn add_when_a_desktop_cannot_start_the_program_should_write_nothing() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    computer.unpack("a=b", "drawn").expect("the files can be written");

    // Act
    let added = computer.entry("a=b").add();

    // Assert
    assert!(matches!(added, Err(DesktopEntryError::UnusableProgram { .. })), "{added:?}");
    assert!(files_in(&computer.home()).is_empty());
}

/// Covers MAINWIN-050: something in the way is reported, stays, and leaves no half of the entry.
#[test]
fn add_when_something_is_in_the_way_should_fail_and_leave_it() {
    for (case, in_the_way) in [("the menu", "applications"), ("the icons", "icons")] {
        // Arrange
        let computer = Computer::new().expect("the files can be written");
        Computer::write(&computer.data(), in_the_way, "mine").expect("the file can be written");

        // Act
        let added = computer.entry("first").add();

        // Assert
        assert!(matches!(added, Err(DesktopEntryError::Failed { .. })), "{case}: {added:?}");
        let files = files_in(&computer.data());
        assert_eq!(files.get(in_the_way).map(String::as_str), Some("mine"), "{case}");
        assert!(!files.contains_key(ENTRY), "{case}: {files:?}");
    }
}

/// Covers MAINWIN-050: what is Rustide's goes, also of another place or an earlier icon, and everything else stays.
#[test]
fn remove_when_the_entry_is_there_should_delete_what_is_rustides_and_nothing_else() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    computer.unpack("newer", "drawn anew").expect("the files can be written");
    computer.entry("first").add().expect("the entry can be written");
    let others = ["applications/other.desktop", "icons/hicolor/48x48/apps/other.png", "icons/hicolor/index.theme"];
    for name in others {
        Computer::write(&computer.data(), name, "other").expect("the file can be written");
    }

    // Act
    let removed = computer.entry("newer").remove();
    let again = computer.entry("newer").remove();

    // Assert
    assert!(matches!(removed, Ok(DesktopEntryChange::Changed)), "{removed:?}");
    assert!(matches!(again, Ok(DesktopEntryChange::Unchanged)), "{again:?}");
    assert_eq!(files_in(&computer.data()).into_keys().collect::<Vec<_>>(), others);
}

/// Covers MAINWIN-050: nothing is made only to find that there is nothing to take away.
#[test]
fn remove_when_nothing_was_ever_added_should_change_nothing() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");

    // Act
    let removed = computer.entry("first").remove();

    // Assert
    assert!(matches!(removed, Ok(DesktopEntryChange::Unchanged)), "{removed:?}");
    assert!(!computer.data().exists());
}

/// Covers MAINWIN-050: a damaged list of icons never leads out of the folder of the icons, and its entry can be renewed.
#[test]
fn add_and_remove_when_the_list_of_icons_is_damaged_should_touch_only_rustides_files() {
    for list in ["", ";;;", "48", "48:", "48:xyz", "../../..:0", "99999999:0", "-1:0", "48:ffffffffffffffffffff"] {
        // Arrange
        let computer = Computer::new().expect("the files can be written");
        let text = format!("[Desktop Entry]\nExec=\"elsewhere\"\nX-Rustide-Icons={list}\n");
        Computer::write(&computer.data(), ENTRY, &text).expect("the entry can be written");
        Computer::write(&computer.data(), "icons/hicolor/index.theme", "other").expect("the file can be written");

        // Act
        let added = computer.entry("first").add();
        let removed = computer.entry("first").remove();

        // Assert
        assert!(matches!(added, Ok(DesktopEntryChange::Changed)), "{list}: {added:?}");
        assert!(matches!(removed, Ok(DesktopEntryChange::Changed)), "{list}: {removed:?}");
        assert_eq!(files_in(&computer.data()).into_keys().collect::<Vec<_>>(), ["icons/hicolor/index.theme"], "{list}");
    }
}

/// Covers MAINWIN-050: the XDG base directory specification says to ignore a path that is empty or not absolute.
#[test]
fn from_environment_when_the_data_folder_is_named_should_use_it_only_if_it_is_absolute() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    let own = computer.folder.path().join("data folder");
    for (value, folder) in [(own.clone(), &own), (PathBuf::from("relative/data"), &computer.data()), (PathBuf::new(), &computer.data())] {
        let mut variables = computer.variables();
        variables.insert("XDG_DATA_HOME", value.clone().into_os_string());

        // Act
        let entry = computer.entry_with("first", &variables, AccountKind::User).expect("the user has a home");
        let added = entry.add();

        // Assert
        assert!(added.is_ok(), "{value:?}: {added:?}");
        assert!(folder.join(ENTRY).is_file(), "{value:?}");
        entry.remove().expect("the entry can be taken away");
    }
}

#[test]
fn from_environment_when_there_is_no_home_should_return_none() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");

    // Act
    let entry = computer.entry_with("first", &BTreeMap::new(), AccountKind::User);

    // Assert
    assert!(entry.is_none());
}

/// Covers MAINWIN-050: only desktops on Linux look for such an entry. This writes nothing.
#[test]
fn of_this_program_when_called_should_be_there_only_on_linux() {
    // Act
    let entry = DesktopEntry::of_this_program(Path::new("assets"));

    // Assert
    assert!(entry.is_none() || cfg!(target_os = "linux"));
}

/// Covers MAINWIN-050: a cache of icons looks again only where the date of this folder has changed.
#[cfg(unix)]
#[test]
fn add_when_an_icon_is_renewed_should_renew_the_date_of_the_theme() {
    // Arrange
    let computer = Computer::new().expect("the files can be written");
    computer.entry("first").add().expect("the entry can be written");
    let theme = computer.data().join("icons/hicolor");
    let long_ago = std::time::SystemTime::UNIX_EPOCH;
    fs::File::open(&theme).and_then(|folder| folder.set_modified(long_ago)).expect("the date can be set");
    fs::remove_file(computer.data().join(icon(48))).expect("the icon can be deleted");

    // Act
    computer.entry("first").add().expect("the icon can be written");

    // Assert
    let date = fs::metadata(&theme).and_then(|metadata| metadata.modified()).expect("the folder has a date");
    assert!(date > long_ago);
}
